"""Make a bounded, uncropped local artwork fit proof; not a use or print approval."""
import argparse
from decimal import Decimal
from hashlib import sha256
from io import BytesIO
import json
import stat
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

from audit_configured_fonts import _reparse
from audit_local_open_assets import CATALOG, _load, _local
from check_asset_print_quality import MAX_BYTES, MAX_PIXELS, MM_PER_INCH, _mm
from prepare_asset_derivatives import _fit_size
from prepare_registered_figure import read_regular

FIELDS = (("Reader fallback", 216, 360), ("Narrow reading field", 288, 420), ("Wide reading field", 520, 480))


def _museum_member(root, relative):
    parts = relative.split("/")
    if (len(parts) != 2 or parts[0] != "premium-open-art" or parts[1] in ("", ".", "..")
            or any(c in relative for c in "\\:")):
        raise ValueError("only explicit dedicated museum-asset paths are accepted")
    path = _local(root / "assets" / relative)
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or _reparse(info) or info.st_nlink > 1:
        raise ValueError("museum source must be an ordinary local file")
    return path, info.st_size


def _print(size, width_mm, height_mm, target_ppi):
    given = (width_mm is not None, height_mm is not None, target_ppi is not None)
    if not any(given):
        return None
    if not all(given) or type(target_ppi) is not int or not 1 <= target_ppi <= 2400:
        raise ValueError("print estimate requires both dimensions and a target PPI")
    w, h = size
    limits = (_mm(width_mm), _mm(height_mm))
    mm_per_pixel = min(limits[0] / Decimal(w), limits[1] / Decimal(h))
    ppi = MM_PER_INCH / mm_per_pixel
    return {
        "requested_box_mm": [width_mm, height_mm],
        "contained_art_mm": [f"{mm_per_pixel*w:.3f}", f"{mm_per_pixel*h:.3f}"],
        "effective_ppi": f"{ppi:.2f}", "requested_ppi": target_ppi,
        "meets_requested_ppi": ppi >= target_ppi,
        "scope": "estimate from source pixels and author-declared physical box; no cropping or print validation",
    }


def prepare(project, asset_id, output, *, width_mm=None, height_mm=None, target_ppi=None):
    root = _local(Path(project) / "unused-artwork-proof-sentinel").parent
    destination = _local(output)
    if destination.exists() or destination.is_symlink():
        raise FileExistsError(destination)
    raw = read_regular(CATALOG, 32 * 1024)
    catalog = _load(raw)
    if catalog["schema"] != "autobookforge.local-open-asset-shortlist.v1":
        raise ValueError("invalid curated artwork set")
    selected = [item for item in catalog["items"] if item["id"] == asset_id and
                item["asset"]["path"].startswith("premium-open-art/")]
    if len(selected) != 1:
        raise ValueError("choose an exact local museum-art ID from the curated shortlist")
    item = selected[0]
    asset, evidence = item["asset"], item["provenance"]
    evidence_path, _ = _museum_member(root, evidence["path"])
    checked = read_regular(evidence_path, 64 * 1024)
    if sha256(checked).hexdigest() != evidence["sha256"]:
        raise ValueError("source provenance pin differs")
    source_path, source_size = _museum_member(root, asset["path"])
    if source_size != asset["bytes"]:
        raise ValueError("source artwork size differs")
    source = read_regular(source_path, MAX_BYTES)
    if sha256(source).hexdigest() != asset["sha256"]:
        raise ValueError("source artwork pin differs")

    artwork_views = []
    with Image.open(BytesIO(source), formats=("JPEG", "PNG")) as probe:
        size = list(probe.size)
        if (size != asset["pixels"] or max(size) > 8192 or size[0]*size[1] > MAX_PIXELS
                or getattr(probe, "is_animated", False) or probe.get_format_mimetype() == "image/apng"):
            raise ValueError("artwork is not a bounded exact-size static image")
        if probe.getexif().get(274, 1) != 1:
            raise ValueError("source is not stored upright; separately pin an upright derivative")
        probe.verify()
    print_fit = _print(size, width_mm, height_mm, target_ppi)
    with (Image.open(BytesIO(source), formats=("JPEG", "PNG")) as image,
          Image.new("RGB", (1112, 566), "#f3efe7") as sheet):
        draw = ImageDraw.Draw(sheet)
        title = ImageFont.load_default(size=22)
        small = ImageFont.load_default(size=13)
        draw.text((18, 12), "Uncropped artwork placement / " + asset_id, font=title, fill="#212722")
        draw.text((18, 42), "Static projection only / original pixels retained / no use or print approval",
                  font=small, fill="#454941")
        x = 18
        for label, width, height in FIELDS:
            y = 80
            draw.text((x, y-19), label, font=small, fill="#252c24")
            draw.rectangle((x, y, x+width-1, y+height-1), fill="#e4dfd4")
            w, h = _fit_size(*size, width, height)
            left, top = x + (width - w)//2, y + (height - h)//2
            with image.resize((w, h), Image.Resampling.LANCZOS) as fitted, fitted.convert("RGBA") as upright:
                with upright.getchannel("A") as alpha:
                    sheet.paste(upright, (left, top), alpha)
            draw.rectangle((left-1, top-1, left+w, top+h), outline="#a49a88")
            artwork_views.append({"field": label, "box_pixels": [width, height],
                                  "fit_pixels": [w, h], "proof_rect_xywh": [left, top, w, h]})
            x += width + 22
        with BytesIO() as buffer:
            sheet.save(buffer, format="PNG", compress_level=6)
            png = buffer.getvalue()
    record = {
        "schema": "autobookforge.local-artwork-fit-proof.v1", "asset_id": asset_id, "title": item["title"],
        "local_catalog_sha256": sha256(raw).hexdigest(), "source_sha256": asset["sha256"],
        "provenance_sha256": evidence["sha256"], "source_bytes": len(source), "source_pixels": size,
        "item_url": item["item_url"], "credit": item["credit"], "source_notice": item["source_notice"],
        "manual_use": "NOT-ASSESSED", "aesthetic_verdict": "NOT-ASSESSED",
        "crop_source_xyxy_exclusive": [0, 0, *size], "screen_views": artwork_views, "print_estimate": print_fit,
        "proof_png": "fit-proof.png", "proof_sha256": sha256(png).hexdigest(), "publication_approved": False,
    }
    destination.mkdir()
    with (destination / "fit-proof.png").open("xb") as output_file:
        output_file.write(png)
    with (destination / "fit-proof.json").open("xb") as output_file:
        output_file.write((json.dumps(record, ensure_ascii=False, indent=2) + "\n").encode("utf8"))
    return record


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project")
    parser.add_argument("asset_id")
    parser.add_argument("output", help="fresh local proof directory")
    parser.add_argument("--width-mm")
    parser.add_argument("--height-mm")
    parser.add_argument("--target-ppi", type=int)
    try:
        print(json.dumps(prepare(**vars(parser.parse_args())), ensure_ascii=True))
    except (OSError, ValueError, SyntaxError, Image.DecompressionBombError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
