"""Create a local cover-wrap SVG mockup with explicit millimetres and a separate guide copy."""
import argparse
from base64 import b64encode
from decimal import Decimal
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import re
import stat

from PIL import Image

from prepare_registered_figure import DIGEST, leaf, line, read_regular

MAX_PNG_BYTES = 4 * 1024 * 1024
MAX_TOTAL_PNG = 6 * 1024 * 1024
PAPER = "#f5f1ea"
SPINE = "#e9e4db"


def _measure(value, lower, upper, label):
    if not isinstance(value, str) or not re.fullmatch(r"[0-9]{1,3}(?:\.[0-9]{1,3})?", value):
        raise ValueError(f"{label} needs millimetres with at most three decimal places")
    number = Decimal(value)
    if not Decimal(lower) <= number <= Decimal(upper):
        raise ValueError(f"{label} must be {lower}–{upper} mm")
    return number


def _number(value):
    return format(value.normalize(), "f")


def _dimensions(trim_width_mm, trim_height_mm, spine_mm, bleed_mm):
    w = _measure(trim_width_mm, "38", "500", "trim width")
    h = _measure(trim_height_mm, "50", "600", "trim height")
    spine = _measure(spine_mm, "0", "100", "spine")
    bleed = _measure(bleed_mm, "0", "20", "bleed")
    return w, h, spine, bleed


def _decode_cover(data):
    try:
        with Image.open(BytesIO(data), formats=("PNG",)) as probe:
            size = probe.size
            if (probe.format != "PNG" or max(size) > 8192 or size[0] * size[1] > 12_000_000
                    or probe.is_animated or probe.get_format_mimetype() == "image/apng"):
                raise ValueError("cover art must be a bounded static PNG")
            probe.verify()
        with Image.open(BytesIO(data), formats=("PNG",)) as image:
            if image.getexif().get(274, 1) != 1:
                raise ValueError("cover PNG must already be stored upright")
            image.load()
    except (OSError, SyntaxError, Image.DecompressionBombError) as exc:
        raise ValueError("cannot fully decode the selected cover PNG") from exc
    return size


def _cover(path, digest, *, limit):
    if (str(path).startswith(("\\\\", "//")) or not leaf(path.name) or path.suffix.lower() != ".png"
            or not isinstance(digest, str) or not DIGEST.fullmatch(digest)):
        raise ValueError("cover art must be explicitly named local PNG with a lowercase SHA-256")
    data = read_regular(path, limit)
    if sha256(data).hexdigest() != digest:
        raise ValueError("cover art differs from its pinned SHA-256")
    size = _decode_cover(data)
    return data, {"filename": path.name, "sha256": digest, "pixels": list(size)}


def _rect(x, y, w, h):
    values = [_number(i) for i in (x, y, w, h)]
    return ' '.join(f'{k}="{v}"' for k, v in zip(("x", "y", "width", "height"), values))


def _svg(w, h, spine, bleed, front, back, guides):
    zero = Decimal(0)
    full_w, full_h = 2*w + spine + 2*bleed, h + 2*bleed
    fold_left, fold_right = bleed + w, bleed + w + spine
    parts = [
        '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" '
        f'width="{_number(full_w)}mm" height="{_number(full_h)}mm" viewBox="0 0 {_number(full_w)} {_number(full_h)}">',
        '<title>Cover wrap placement proof</title>' if guides else '<title>Cover wrap artwork mockup</title>',
        f'<rect {_rect(zero, zero, full_w, full_h)} fill="{PAPER}" />',
    ]
    if spine:
        parts.append(f'<rect {_rect(fold_left, zero, spine, full_h)} fill="{SPINE}" />')
    for image, x in ((back, bleed), (front, fold_right)):
        if image is not None:
            encoded = b64encode(image).decode("ascii")
            parts.append(f'<image {_rect(x, bleed, w, h)} preserveAspectRatio="xMidYMid meet" '
                         f'xlink:href="data:image/png;base64,{encoded}" />')
    if guides:
        parts.extend([
            '<g id="nonprinting-proof-guides" fill="none" stroke="#765136" stroke-width="0.24" stroke-dasharray="1.25 .7">',
            f'<rect {_rect(bleed, bleed, 2*w+spine, h)} />',
        ])
        for fold in sorted({fold_left, fold_right}):
            x = _number(fold)
            parts.append(f'<line x1="{x}" x2="{x}" y1="{_number(bleed)}" y2="{_number(bleed+h)}" />')
        parts.append('</g>')
    parts.append('</svg>')
    return ("\n".join(parts) + "\n").encode("ascii")


def prepare(front, output, *, front_sha256, back=None, back_sha256=None,
            trim_width_mm, trim_height_mm, spine_mm, bleed_mm, scope):
    geometry = _dimensions(trim_width_mm, trim_height_mm, spine_mm, bleed_mm)
    w, h, spine, bleed = geometry
    front = Path(front)
    if str(front).startswith(("\\\\", "//")):
        raise ValueError("choose only a local cover file")
    front = front.absolute()
    folder = front.parent
    if any(p.is_symlink() or (getattr(p.lstat(), "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT)
           for p in (folder, *folder.parents)):
        raise ValueError("cover folder must not use a symbolic link or reparse point")
    if not isinstance(output, str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,63}", output):
        raise ValueError("output must be a new adjacent directory name")
    dest = folder / output
    if dest.exists() or dest.is_symlink():
        raise FileExistsError(dest)
    if not line(scope, 512):
        raise ValueError("record the intended use explicitly")
    if (back is None) != (back_sha256 is None):
        raise ValueError("optional back and its SHA-256 must be specified together")
    front_data, front_record = _cover(front, front_sha256, limit=MAX_PNG_BYTES)
    back_data, back_record = None, None
    if back is not None:
        if not leaf(back) or back.casefold() == front.name.casefold():
            raise ValueError("optional back needs a distinct adjacent PNG filename")
        back_data, back_record = _cover(folder / back, back_sha256, limit=min(MAX_PNG_BYTES, MAX_TOTAL_PNG-len(front_data)))
    exact = _svg(*geometry, front_data, back_data, False)
    annotated = _svg(*geometry, front_data, back_data, True)
    artifacts = [("wrap-art.svg", exact), ("wrap-check.svg", annotated)]
    receipt = {
        "schema": "autobookforge.cover-wrap-proof.v1", "recorded_intended_use": scope,
        "units": "mm", "trim": [_number(w), _number(h)], "spine": _number(spine), "bleed": _number(bleed),
        "canvas": [_number(2*w + spine + 2*bleed), _number(h + 2*bleed)],
        "panel_order": ["back", "spine", "front"], "fit": "contain-inside-trim",
        "bleed_content": "neutral-background-only", "front": front_record, "back": back_record,
        "outputs": [{"file":name,"sha256":sha256(data).hexdigest(),"guides":name=="wrap-check.svg"}
                    for name,data in artifacts], "publication_approved": False, "printer_profile": None,
    }
    dest.mkdir()
    for name, data in artifacts:
        with (dest / name).open("xb") as stream:
            stream.write(data)
    with (dest / "receipt.json").open("xb") as stream:
        stream.write((json.dumps(receipt, ensure_ascii=False, indent=2) + "\n").encode("utf8"))
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("front")
    parser.add_argument("output", help="new directory name beside the front cover")
    parser.add_argument("--front-sha256", required=True)
    parser.add_argument("--back", help="optional distinct adjacent PNG basename")
    parser.add_argument("--back-sha256")
    for default in ("trim-width-mm", "trim-height-mm", "spine-mm", "bleed-mm"):
        parser.add_argument("--"+default, required=True)
    parser.add_argument("--use", dest="scope", required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(prepare(**vars(args)), ensure_ascii=False))
    except (OSError, ValueError) as exc:
        parser.error(str(exc))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
