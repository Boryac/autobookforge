"""Check one explicitly pinned local EPUB, cover and promo design scope without recoloring."""

import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import re

from PIL import Image

from autobookforge.api.artifact_receipt import EPUB_RECEIPT_LIMIT
from autobookforge.api.artifact_spine import _OPF, _XHTML, _open_epub_package, _read_xml
from editorial_proposal import read_bounded, write_new
from preflight_community_cleanup_rules import _decode
from prepare_cover_promos import FORMATS, HERO_FORMAT, STORY_FORMAT, _fit, _story_crops


SCHEMA = "autobookforge.visual-edition-witness.v1"
REPORT = "autobookforge.visual-edition-coherence.v1"
MAX_POLICY = MAX_RECEIPT = 16 * 1024
MAX_IMAGE = 8 * 1024 * 1024
MAX_CSS = 256 * 1024
HEX = re.compile(r"#[0-9A-Fa-f]{6}\Z")
PIN = re.compile(r"[0-9a-f]{64}\Z")
CHAPTER = re.compile(r"chap_[0-9]{4}\.xhtml\Z")
MAIN = "style/main.css"
COVER = "cover.png"


def digest(raw):
    return sha256(raw).hexdigest()


def _rgb(value):
    if not isinstance(value, str) or not HEX.fullmatch(value):
        raise ValueError("choose six-digit RGB colors")
    return tuple(bytes.fromhex(value[1:]))


def _policy(raw):
    if not 0 < len(raw) <= MAX_POLICY:
        raise ValueError("visual design declaration outside limit")
    row = _decode(raw)
    pins = {"epub_sha256", "cover_sha256", "main_css_sha256", "promo_receipt_sha256"}
    keys = {"schema", "design_id", "chapter", "chapter_accent", "cover_swatches", "promo_matte", *pins}
    if (not isinstance(row, dict) or row.keys() != keys or row["schema"] != SCHEMA
        or any(not isinstance(row[key], str) or not PIN.fullmatch(row[key]) for key in pins)
        or not isinstance(row["design_id"], str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,63}", row["design_id"])
        or not isinstance(row["chapter"], str) or not CHAPTER.fullmatch(row["chapter"])
        or not isinstance(row["cover_swatches"], dict) or row["cover_swatches"].keys() != {"paper", "rule"}):
        raise ValueError("design must bind one local edition, cover, chapter, palette and promo receipt")
    for swatch in row["cover_swatches"].values():
        if (not isinstance(swatch, dict) or swatch.keys() != {"xy", "hex"} or not isinstance(swatch["xy"], list)
            or len(swatch["xy"]) != 2 or any(type(i) is not int or i < 0 for i in swatch["xy"])):
            raise ValueError("choose exact upper-left coordinates of two 3 by 3 cover swatches")
        _rgb(swatch["hex"])
    if _rgb(row["cover_swatches"]["paper"]["hex"]) == _rgb(row["cover_swatches"]["rule"]["hex"]):
        raise ValueError("cover paper and rule swatches must differ")
    _rgb(row["chapter_accent"])
    _rgb(row["promo_matte"])
    return row


def _bytes(archive, members, name, limit):
    info = members.get(name)
    if info is None or not 0 < info.file_size <= limit or info.is_dir():
        raise ValueError("missing or unsupported edition resource")
    with archive.open(info) as stream:
        data = stream.read(info.file_size + 1)
    if len(data) != info.file_size:
        raise ValueError("edition resource length changed")
    return data


def _check_chapter_and_cover(epub, cover, policy):
    with _open_epub_package(epub, policy["epub_sha256"]) as (archive, members, package, opf):
        base = package.rpartition("/")[0]
        base = base + "/" if base else ""
        items = opf.findall(f"{_OPF}manifest/{_OPF}item")
        spine = opf.findall(f"{_OPF}spine/{_OPF}itemref")
        covers = [item for item in items if "cover-image" in item.get("properties", "").split()]
        if (len(covers) != 1 or sum(item.get("href") == COVER for item in items) != 1
            or (covers[0].get("href"), covers[0].get("media-type")) != (COVER, "image/png")):
            raise ValueError("edition must declare exactly one local PNG cover")
        if _bytes(archive, members, base + COVER, MAX_IMAGE) != cover:
            raise ValueError("edition cover bytes differ from the selected source PNG")
        front = [item for item in items if spine and item.get("id") == spine[0].get("idref")]
        if len(front) != 1 or (front[0].get("href"), front[0].get("media-type")) != ("cover.xhtml", "application/xhtml+xml"):
            raise ValueError("edition lacks one dedicated native front-cover page")
        front_doc, _ = _read_xml(archive, members, base + "cover.xhtml", allow_html_doctype=True)
        if (front_doc.tag != _XHTML + "html"
            or [img.get("src") for img in front_doc.findall(f".//{_XHTML}img")] != [COVER]):
            raise ValueError("front cover page does not show the exact local cover resource")
        styles = [item for item in items if item.get("href") == MAIN]
        chapters = [item for item in items if item.get("href") == policy["chapter"]]
        if (len(styles) != 1 or styles[0].get("media-type") != "text/css" or len(chapters) != 1
            or chapters[0].get("media-type") != "application/xhtml+xml" or not chapters[0].get("id")):
            raise ValueError("main CSS or selected chapter is not uniquely declared with its expected media type")
        chapter_id = chapters[0].get("id")
        if (sum(item.get("id") == chapter_id for item in items) != 1
            or sum(ref.get("idref") == chapter_id for ref in spine) != 1):
            raise ValueError("selected chapter is not unique in the EPUB spine")
        chapter, _ = _read_xml(archive, members, base + policy["chapter"], allow_html_doctype=True)
        stylesheets = [link.get("href") for link in chapter.findall(f"{_XHTML}head/{_XHTML}link")
                       if "stylesheet" in link.get("rel", "").lower().split()]
        headings = [heading for heading in chapter.findall(f".//{_XHTML}h1")
                    if "chapter-title" in heading.get("class", "").split()]
        if (chapter.tag != _XHTML + "html" or stylesheets.count(MAIN) != 1 or len(headings) != 1
            or "no-opening-ornament" in headings[0].get("class", "").split()):
            raise ValueError("chapter does not link the pinned stylesheet and expose the heading accent role")
        css = _bytes(archive, members, base + MAIN, MAX_CSS)
    if digest(css) != policy["main_css_sha256"]:
        raise ValueError("edition stylesheet is stale for the selected design")
    text = re.sub(r"/\*.*?\*/", "", css.decode("utf8"), flags=re.S)
    accent = policy["chapter_accent"].upper()
    declarations = re.findall(r"--abf-vermilion\s*:\s*(#[0-9a-fA-F]{6})\s*;", text)
    roots = re.findall(r"(?m)^\s*:root\s*\{([^{}]*)\}", text)
    ornaments = re.findall(r"(?m)^\s*h1\.chapter-title::before\s*\{([^{}]*)\}", text)
    paint = re.compile(r"background-color\s*:\s*var\(\s*--abf-vermilion\s*,\s*" + accent + r"\s*\)\s*;", re.I)
    if ([value.upper() for value in declarations] != [accent]
        or not any(re.search(r"--abf-vermilion\s*:\s*" + accent + r"\s*;", root, re.I) for root in roots)
        or len(ornaments) != 1 or not paint.search(ornaments[0])):
        raise ValueError("declared chapter ornament does not match the exact pinned accent token and fallback")


def _check_patch(image, xy, color):
    x, y = xy
    if x + 3 > image.width or y + 3 > image.height:
        raise ValueError("declared color swatch is outside its image")
    return all(image.getpixel((u, v)) == color for u in range(x, x+3) for v in range(y, y+3))


def _check_promo_outputs(cover, receipt, policy, load_promo):
    if (not isinstance(receipt, dict) or receipt.get("schema") != "autobookforge.cover-promo.v1"
        or receipt.get("source_sha256") != policy["cover_sha256"] or receipt.get("added_copy") is not False
        or receipt.get("publication_approved") is not False or not isinstance(receipt.get("outputs"), list)
        or not 2 <= len(receipt["outputs"]) <= 4):
        raise ValueError("promo receipt does not identify the exact same edition cover")
    outputs = receipt["outputs"]
    choices = (*FORMATS, HERO_FORMAT, STORY_FORMAT)
    by_name = {fmt[0]: fmt for fmt in choices}
    if not all(isinstance(row, dict) and isinstance(row.get("file"), str) for row in outputs):
        raise ValueError("promo receipt contains an unexpected local format")
    names = tuple(row["file"] for row in outputs)
    baseline = tuple(fmt[0] for fmt in FORMATS)
    hero, story = HERO_FORMAT[0], STORY_FORMAT[0]
    if names[:len(baseline)] != baseline or names[len(baseline):] not in ((), (hero,), (story,), (hero, story)):
        raise ValueError("promo receipt contains an unexpected local format order")
    checked = []
    with Image.open(BytesIO(cover), formats=("PNG",)) as source:
        if (source.mode != "RGB" or getattr(source, "is_animated", False) or source.width * source.height > 12_000_000
            or list(source.size) != receipt.get("source_pixels")):
            raise ValueError("expected the exact bounded opaque cover PNG")
        for sample in policy["cover_swatches"].values():
            if not _check_patch(source, sample["xy"], _rgb(sample["hex"])):
                raise ValueError("actual cover pixels do not match the selected design swatch")
        for filename, row in zip(names, outputs, strict=True):
            _, canvas, fit_box = by_name[filename]
            fields = {"file", "canvas_pixels", "cover_rect_xywh", "sha256"}
            if filename == story:
                fields.add("verified_center_crops")
            w, h = _fit(*source.size, *fit_box)
            x, y = (canvas[0]-w)//2, (canvas[1]-h)//2
            if (row.keys() != fields
                or row["file"] != filename or row["canvas_pixels"] != list(canvas)
                or row["cover_rect_xywh"] != [x, y, w, h] or not isinstance(row["sha256"], str)
                or not PIN.fullmatch(row["sha256"])):
                raise ValueError("promo receipt contains an unexpected local format or fitted cover rectangle")
            crops = _story_crops(canvas, [x, y, w, h]) if filename == story else None
            if crops is not None and row["verified_center_crops"] != crops:
                raise ValueError("promo Story center crop evidence differs from checked geometry")
            data = load_promo(filename, MAX_IMAGE)
            if not 0 < len(data) <= MAX_IMAGE or digest(data) != row["sha256"]:
                raise ValueError("promo artifact differs from its pinned receipt")
            with Image.open(BytesIO(data), formats=("PNG",)) as image:
                if image.mode != "RGB" or image.size != canvas or getattr(image, "is_animated", False):
                    raise ValueError("promo must be the recorded static canvas")
                if not _check_patch(image, (0, 0), _rgb(policy["promo_matte"])):
                    raise ValueError("actual promo matte differs from the selected paper swatch")
                with image.crop((x, y, x+w, y+h)) as positioned, source.resize((w, h), Image.Resampling.LANCZOS) as fitted:
                    if positioned.tobytes() != fitted.tobytes():
                        raise ValueError("promo does not preserve precisely the fitted edition cover pixels")
            artifact = {"file": filename, "sha256": row["sha256"]}
            if crops is not None:
                artifact["verified_center_crops"] = crops
            checked.append(artifact)
    return checked


def evaluate(epub, cover, promo_receipt, raw_policy, load_promo):
    if (not 0 < len(epub) <= EPUB_RECEIPT_LIMIT or not 0 < len(cover) <= MAX_IMAGE
        or not 0 < len(promo_receipt) <= MAX_RECEIPT):
        raise ValueError("visual edition exceeds its input bounds")
    policy = _policy(raw_policy)
    if any(digest(data) != policy[key] for key, data in (("epub_sha256", epub), ("cover_sha256", cover),
                                                       ("promo_receipt_sha256", promo_receipt))):
        raise ValueError("visual edition evidence is stale for the exact design declaration")
    _check_chapter_and_cover(epub, cover, policy)
    checked = _check_promo_outputs(cover, _decode(promo_receipt), policy, load_promo)
    return {"schema": REPORT, "state": "matched_declared_scope", "design_id": policy["design_id"],
            "declaration_sha256": digest(raw_policy), "epub_sha256": policy["epub_sha256"],
            "cover_sha256": policy["cover_sha256"], "chapter": policy["chapter"],
            "main_css_sha256": policy["main_css_sha256"], "chapter_accent": policy["chapter_accent"].upper(),
            "promo_receipt_sha256": policy["promo_receipt_sha256"], "promo_outputs": checked,
            "rendered_reader_verified": False, "publication_approved": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ("epub", "cover", "promo_receipt", "declaration", "report"):
        parser.add_argument(field, type=Path)
    args = parser.parse_args()
    try:
        if (args.epub.suffix.lower() != ".epub" or args.cover.suffix.lower() != ".png"
            or any(path.suffix.lower() != ".json" for path in (args.promo_receipt, args.declaration, args.report))):
            raise ValueError("choose explicit local EPUB, cover PNG, declarations and fresh JSON report")
        result = evaluate(read_bounded(args.epub, EPUB_RECEIPT_LIMIT), read_bounded(args.cover, MAX_IMAGE),
                          read_bounded(args.promo_receipt, MAX_RECEIPT), read_bounded(args.declaration, MAX_POLICY),
                          lambda name, limit: read_bounded(args.promo_receipt.parent / name, limit))
        write_new(args.report, (json.dumps(result, ensure_ascii=True, sort_keys=True, indent=2) + "\n").encode("ascii"))
    except (OSError, ValueError, SyntaxError, RecursionError, Image.DecompressionBombError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
