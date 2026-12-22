"""Optional verified vector PDF for an existing local AutoBookForge cover-wrap recipe."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import subprocess
import tempfile
import xml.etree.ElementTree as ET

import pymupdf

TYPST = "081217a463adb006f8894b44227fe4b9c9e91fc85f5463d5948e8370db9bb31e"
FONT = "63515eb0622d589a2f4062e8757c598b3da3bffd053f69abd181c210158ef10c"
NS = "{http://www.w3.org/2000/svg}"
MM = 72 / 25.4
# EAN-13 symbol alphabets; read back from pixels, not AutoBookForge's bits.
L = "0001101 0011001 0010011 0111101 0100011 0110001 0101111 0111011 0110111 0001011".split()
G = "0100111 0110011 0011011 0100001 0011101 0111001 0000101 0010001 0001001 0010111".split()
P = "LLLLLL LLGLGG LLGGLG LLGGGL LGLLGG LGGLLG LGGGLL LGLGLG LGLGGL LGGLGL".split()


def need(ok, reason):
    if not ok:
        raise ValueError(reason)


def file(path):
    p = Path(path).absolute()
    need(not any(q.is_symlink() or q.is_junction() for q in [p, *p.parents]), "Linked input or output path is not accepted.")
    return p


def pinned(path, digest):
    p = file(path)
    need(p.is_file() and 0 < p.stat().st_size <= 160 * 1024 * 1024, f"Unrecognized local artifact: {p.name}")
    with p.open("rb") as raw:
        need(hashlib.file_digest(raw, "sha256").hexdigest() == digest, f"Unrecognized local artifact: {p.name}")
    return p


def records(pairs):
    result = {}
    for key, val in pairs:
        need(key not in result, f"Duplicate JSON key: {key}")
        result[key] = val
    return result


def run(cmd, cwd=None, env=None):
    s = subprocess.run(list(map(str, cmd)), cwd=cwd, env=env, capture_output=True, timeout=60)
    if s.returncode:
        raise ValueError(s.stderr[:3000].decode("utf8", "replace"))


def sections(recipe):
    spec = recipe["spec"]
    need(set(spec) == {"trim_width_um", "trim_height_um", "spine_width_um", "bleed_um", "safe_inset_um"}, "Unexpected cover geometry fields.")
    for n in spec.values():
        need(type(n) is int and 0 <= n <= 510_000, "Geometry must use bounded integer micrometres.")
    cover = {}
    for key in ("back", "front", "spine"):
        p = recipe[key]
        allowed = {"ink", "background", "title"} if key == "spine" else {"ink", "background", "lines", "image"}
        need(set(p) <= allowed and p.get("image") is None, "This verified proof mode allows solid panels only; arbitrary illustrations are not certified.")
        if key == "spine":
            title = p.get("title", "")
            need(isinstance(title, str), "Expected a literal spine title.")
            cover[key] = [title] if title else []
        else:
            cover[key] = p.get("lines", [])
            need(isinstance(cover[key], list), "Expected an array of literal panel lines.")
    for lines in cover.values():
        need(len(lines) <= 20 and all(isinstance(s, str) and s.strip() and len(s) <= 160 for s in lines), "Invalid literal panel copy.")
    width = (2 * spec["trim_width_um"] + spec["spine_width_um"] + 2 * spec["bleed_um"]) / 1000
    height = (spec["trim_height_um"] + 2 * spec["bleed_um"]) / 1000
    need(50 <= width <= 900 and 50 <= height <= 500, "Unsupported cover sheet geometry.")
    return width, height, cover


def region(element):
    return mbox(*(float(element[k]) / 1000 * MM for k in ("x", "y", "width", "height")))


def mbox(x, y, w, h):
    return pymupdf.Rect(x, y, x + w, y + h)


def tight(s):
    return "".join(s.split())


def audit_text(page, svg, cover):
    rows = []
    for block in page.get_text("dict")["blocks"]:
        for line in block.get("lines", []):
            spans = line["spans"]
            box = pymupdf.Rect()
            for span in spans:
                box |= pymupdf.Rect(span["bbox"])
            rows.append((tight("".join(s["text"] for s in spans)), box))
    result = {}
    for key, lines in cover.items():
        if not lines:
            result[key] = []
            continue
        clip = svg.find(f".//{NS}clipPath[@id='{key}-text-clip']/{NS}rect")
        need(clip is not None, f"Missing safe text region for {key}.")
        safe = region(clip.attrib)
        used = set()
        result[key] = []
        for line in lines:
            matches = [
                (i, box) for i, (value, box) in enumerate(rows)
                if value == tight(line) and i not in used
                and box.x0 >= safe.x0 - 0.35 * MM and box.x1 <= safe.x1 + 0.35 * MM
                and box.y0 >= safe.y0 - 0.35 * MM and box.y1 <= safe.y1 + 0.35 * MM
            ]
            need(len(matches) > 0, f"Missing or too close to the safe inset: {key} text.")
            i, box = matches[0]
            used.add(i)
            result[key].append([q / MM for q in box])
    return result


def audit_barcode(page, svg, isbn):
    node = svg.find(f".//{NS}svg[@id='isbn-barcode']")
    need((node is not None) == bool(isbn), "Unexpected missing or unrequested barcode.")
    if node is None:
        return None
    box = region(node.attrib)
    need(abs(box.width / MM - 37.29) < 0.015 and abs(box.height / MM - 26.4) < 0.015, "ISBN field is incorrectly scaled.")
    module = box.width / 113
    y = box.y0 + box.height * 0.44
    magnification = 8
    raster = page.get_pixmap(matrix=pymupdf.Matrix(magnification, magnification),
                             clip=pymupdf.Rect(box.x0, y - 1, box.x1, y + 1),
                             colorspace=pymupdf.csGRAY, alpha=False)
    values = []
    yy = math.floor(y * magnification) - raster.y
    for j in range(113):
        x = math.floor((box.x0 + (j + .5) * module) * magnification) - raster.x
        val, = raster.pixel(x, yy)
        need(val < 70 or val > 190, "Ambiguous EAN-13 module in the rasterized proof.")
        values.append(val)
    bits = "".join("1" if val < 70 else "0" for val in values)
    need(bits[:11] == "0" * 11 and bits[-7:] == "0" * 7, "ISBN quiet zone was obscured.")
    in_field = [k for k in range(raster.width)
                if box.x0 <= (raster.x + k + .5) / magnification <= box.x1]
    black = [k for k in in_field if raster.pixel(k, yy)[0] < 100]
    need(bool(black), "No black ISBN guard found in rendered cover.")
    left_mm = ((raster.x + black[0] + .5) / magnification - box.x0) / MM
    right_mm = (box.x1 - (raster.x + black[-1] + .5) / magnification) / MM
    need(abs(left_mm - 11 * module / MM) < .075 and abs(right_mm - 7 * module / MM) < .075,
         "Measured ISBN quiet bands differ from the intended physical widths.")
    bars = bits[11:-7]
    need(bars[:3] == bars[-3:] == "101" and bars[45:50] == "01010", "ISBN guard bars were changed.")
    ls, parity = [], []
    for j in range(6):
        code = bars[3 + j * 7:10 + j * 7]
        alphabet, letter = (L, "L") if code in L else (G, "G")
        need(code in alphabet, "Invalid left EAN-13 symbol.")
        ls.append(str(alphabet.index(code)))
        parity.append(letter)
    rset = ["".join("1" if bit == "0" else "0" for bit in code) for code in L]
    rr = [bars[50 + j * 7:57 + j * 7] for j in range(6)]
    pattern = "".join(parity)
    need(pattern in P and all(x in rset for x in rr), "Invalid EAN-13 parity or right symbol.")
    decoded = str(P.index(pattern)) + "".join(ls) + "".join(str(rset.index(x)) for x in rr)
    need(decoded == isbn and sum(int(v) * (1 if j % 2 == 0 else 3) for j, v in enumerate(decoded)) % 10 == 0,
         "Physically decoded ISBN does not match the supplied ISBN-13.")
    return {"decoded_isbn13": decoded, "field_mm": [box.width / MM,box.height / MM],
            "module_mm": module / MM, "left_quiet_modules": 11, "right_quiet_modules": 7,
            "measured_quiet_mm":[left_mm,right_mm],
            "scanline_dpi": 72 * magnification, "sampled_modules": len(bars)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("abf", "typst", "font", "manifest", "out"):
        parser.add_argument("--" + key, required=True)
    parser.add_argument("--isbn", help="Explicit ISBN already present in your authorized copy; never generated.")
    args = parser.parse_args()
    out = file(args.out)
    need(out.suffix.lower() == ".pdf" and out.parent.is_dir() and not out.exists(), "Output must be a new local .pdf in an existing ordinary folder.")
    manifest = file(args.manifest)
    need(manifest.is_file(), "Manifest must be a local ordinary file.")
    with manifest.open("rb") as f:
        raw = f.read(64 * 1024 + 1)
    need(len(raw) <= 64 * 1024, "Cover manifest is too large.")
    recipe = json.loads(raw, object_pairs_hook=records)
    need(set(recipe) <= {"spec","front","spine","back","show_proof_guides"}, "Unknown fields in the cover proof manifest.")
    w,h,cover = sections(recipe)
    isbn = re.sub(r"[- ]", "", args.isbn) if args.isbn else None
    need(not args.isbn or (isbn and re.fullmatch(r"(?:978|979)[0-9]{10}", isbn)), "Supply an actual ISBN-13 string in the existing cover format.")
    abf = file(args.abf)
    typst = pinned(args.typst,TYPST)
    font = pinned(args.font,FONT)
    font_bytes = font.read_bytes()
    need(hashlib.sha256(font_bytes).hexdigest() == FONT, "The exact proof font changed before staging.")
    face = pymupdf.Font(fontbuffer=font_bytes)
    all_text = "".join(line for group in cover.values() for line in group) + (("ISBN " + isbn) if isbn else "")
    missing = sorted({ch for ch in all_text if not ch.isspace() and not face.has_glyph(ord(ch), fallback=0)})
    need(not missing, "Pinned local proof font is missing: " + "".join(missing))
    env = {k:v for k,v in os.environ.items() if k not in {"TYPST_FONT_PATHS","TYPST_ROOT"}}
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=".abf-cover-proof-") as td:
        d=Path(td)
        original=d/"authored.svg"
        render=d/"proof.svg"
        locked_manifest=d/"cover.json"
        locked_manifest.write_bytes(raw)
        args_abf=[abf,"cover-wrap",locked_manifest,"--out",original]
        if isbn: args_abf+=["--isbn",isbn]
        run(args_abf)
        # Canonical renderer owns font attributes; quoted authored XML is escaped.
        data=original.read_text(encoding="utf8").replace('font-family="sans-serif"','font-family="Noto Serif TC"').replace('font-family="monospace"','font-family="Noto Serif TC"')
        svg=ET.fromstring(data)
        render.write_text(data,encoding="utf8")
        (d/"proof.typ").write_text(f'#set page(width: {w:.3f}mm, height: {h:.3f}mm, margin: 0mm)\n#image("proof.svg", width: {w:.3f}mm, height: {h:.3f}mm, fit: "contain")\n',encoding="utf8")
        copied=d/"fonts"; copied.mkdir()
        (copied/"NotoSerifTC-Regular.otf").write_bytes(font_bytes)
        run([typst,"compile","--ignore-system-fonts","--ignore-embedded-fonts","--font-path",copied,"--root",d,"--creation-timestamp","0",d/"proof.typ",d/"proof.pdf"],cwd=d,env=env)
        with pymupdf.open(d/"proof.pdf") as proof:
            need(len(proof)==1, "Expected one physical vector cover sheet.")
            page=proof[0]
            need(abs(page.rect.width / MM-w)<.015 and abs(page.rect.height / MM-h)<.015, "Incorrect physical cover box.")
            need(not page.get_images(), "Solid cover proof unexpectedly includes a rasterized panel.")
            copy=audit_text(page,svg,cover)
            barcode=audit_barcode(page,svg,isbn)
            need(any("NotoSerifTC" in info[3] for info in page.get_fonts()), "Expected the pinned face in actual PDF.")
        digest=hashlib.sha256((d/"proof.pdf").read_bytes()).hexdigest()
        os.link(d/"proof.pdf",out)
    print(json.dumps({"proof":str(out),"sha256":digest,"sheet_mm":[w,h],"copy_boxes_mm":copy,"isbn_readback":barcode,
                      "scope":"Offline visual geometry and software scanline proof only; no ISBN issuance, printer approval, color proofing or physical scanner certification."},ensure_ascii=True,indent=2))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError) as err:
        raise SystemExit(str(err))

