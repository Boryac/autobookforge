"""Render bounded artwork-only promo PNGs from an explicitly selected local cover."""
import argparse
import base64
import binascii
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import re
import stat

from PIL import Image, ImageDraw, ImageFilter, __version__ as PILLOW_VERSION

from prepare_registered_figure import DIGEST, leaf, line, read_regular

FORMATS = (
    ("promo-square.png", (1080, 1080), (780, 876)),
    ("promo-portrait.png", (1080, 1440), (900, 1194)),
)
HERO_FORMAT = ("promo-hero.png", (1600, 900), (920, 540))
STORY_FORMAT = ("promo-story.png", (1080, 1920), (900, 900))
_STORY_CROP_INSET = 72
PAPER = (245, 241, 234)
MAX_SOURCE = 8 * 1024 * 1024


def _fit(width, height, max_width, max_height):
    if width <= max_width and height <= max_height:
        return width, height
    if width * max_height >= height * max_width:
        return max_width, max(1, (2 * height * max_width + width) // (2 * width))
    return max(1, (2 * width * max_height + height) // (2 * height)), max_height


def _render(cover, canvas_size, fit_box):
    width, height = _fit(*cover.size, *fit_box)
    x, y = (canvas_size[0] - width) // 2, (canvas_size[1] - height) // 2
    with Image.new("L", canvas_size, 0) as mask:
        draw = ImageDraw.Draw(mask)
        draw.rectangle((x, y+7, x+width-1, y+height+7), fill=43)
        with mask.filter(ImageFilter.GaussianBlur(radius=15)) as shadow:
            with Image.new("RGB", canvas_size, PAPER) as panel:
                panel.paste((66, 57, 43), (0, 0) + canvas_size, shadow)
                ImageDraw.Draw(panel).rectangle((x-1, y-1, x+width, y+height), fill=(191, 182, 164))
                panel.paste((255, 255, 255), (x, y, x+width, y+height))
                with cover.resize((width, height), Image.Resampling.LANCZOS) as sized:
                    panel.paste(sized, (x, y), sized.getchannel("A"))
                panel.info.clear()
                with BytesIO() as output:
                    panel.save(output, format="PNG", compress_level=6)
                    artifact = output.getvalue()
    if len(artifact) > MAX_SOURCE:
        raise ValueError("generated promo exceeds its 8 MiB limit")
    return artifact, [x, y, width, height]


def _story_crops(canvas, placement):
    """Check publication-independent center crops against actual cover geometry."""
    width, height = canvas
    x, y, cover_w, cover_h = placement
    checked = []
    inset = _STORY_CROP_INSET
    for label, ratio_w, ratio_h in (("1:1", 1, 1), ("4:5", 4, 5)):
        crop_w = width
        crop_h = (width*ratio_h)//ratio_w
        crop_y = (height-crop_h)//2
        if not (x >= inset and y >= crop_y+inset and x+cover_w <= crop_w-inset
                and y+cover_h <= crop_y+crop_h-inset):
            raise ValueError("Story cover does not fit both checked centered crops with their inset.")
        checked.append({"aspect":label,"rect_xywh":[0,crop_y,crop_w,crop_h],"inset_pixels":inset})
    return checked


def prepare(source, output, *, expected_sha256, scope, hero=False, story=False):
    source = Path(source)
    expected_format = {".jpg":"JPEG", ".jpeg":"JPEG", ".png":"PNG"}.get(source.suffix.lower())
    if (str(source).startswith(("\\\\", "//")) or not leaf(source.name) or not expected_format
            or not isinstance(expected_sha256, str) or not DIGEST.fullmatch(expected_sha256)):
        raise ValueError("choose a local named PNG/JPEG cover and its lowercase SHA-256")
    if not line(scope, 512):
        raise ValueError("record the intended use explicitly")
    directory = source.absolute().parent
    if any(p.is_symlink() or (getattr(p.lstat(), "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT)
           for p in (directory, *directory.parents)):
        raise ValueError("cover folder must not use a symbolic link or reparse point")
    if not isinstance(output, str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,63}", output):
        raise ValueError("output must be a new adjacent directory name")
    dest = directory / output
    if dest.exists() or dest.is_symlink():
        raise FileExistsError(dest)
    original = read_regular(source, MAX_SOURCE)
    digest = sha256(original).hexdigest()
    if digest != expected_sha256:
        raise ValueError("cover bytes differ from the declared SHA-256")
    prepared = []
    try:
        with Image.open(BytesIO(original), formats=("PNG", "JPEG")) as probe:
            source_size = probe.size
            if (probe.format != expected_format or max(source_size) > 8192
                    or source_size[0] * source_size[1] > 12_000_000
                    or getattr(probe, "is_animated", False) or probe.get_format_mimetype() == "image/apng"):
                raise ValueError("cover must be a bounded static PNG or JPEG matching its filename")
            probe.verify()
        with Image.open(BytesIO(original), formats=("PNG", "JPEG")) as image:
            if image.getexif().get(274, 1) != 1:
                raise ValueError("cover is not stored upright; review and re-pin an upright derivative")
            with image.convert("RGBA") as cover:
                formats = FORMATS + ((HERO_FORMAT,) if hero else ()) + ((STORY_FORMAT,) if story else ())
                for name, canvas_size, fit_box in formats:
                    artifact, placement = _render(cover, canvas_size, fit_box)
                    record = {"file":name,"canvas_pixels":list(canvas_size),
                              "cover_rect_xywh":placement,"sha256":sha256(artifact).hexdigest()}
                    if name == STORY_FORMAT[0]:
                        record["verified_center_crops"] = _story_crops(canvas_size, placement)
                    prepared.append((name, artifact, record))
    except (OSError, SyntaxError, Image.DecompressionBombError) as exc:
        raise ValueError("cannot fully decode the selected cover") from exc
    receipt = {"schema":"autobookforge.cover-promo.v1", "source":source.name, "source_sha256":digest,
               "source_pixels":list(source_size), "recorded_intended_use":scope,
               "renderer":"Pillow " + PILLOW_VERSION, "added_copy":False, "publication_approved":False,
               "outputs":[record for _, _, record in prepared]}
    dest.mkdir()
    for name, artifact, _ in prepared:
        with (dest / name).open("xb") as stream:
            stream.write(artifact)
    with (dest / "receipt.json").open("xb") as stream:
        stream.write((json.dumps(receipt, ensure_ascii=False, indent=2) + "\n").encode("utf8"))
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source")
    parser.add_argument("output", help="new directory name beside the local cover")
    parser.add_argument("--sha256", required=True, dest="expected_sha256")
    intended_use = parser.add_mutually_exclusive_group(required=True)
    intended_use.add_argument("--use", dest="scope")
    intended_use.add_argument("--use-utf8-base64", help="exact authored use from a local Web handoff")
    parser.add_argument("--hero", action="store_true", help="also render a 1600x900 landscape hero")
    parser.add_argument("--story", action="store_true", help="also render a 1080x1920 portrait with checked center crops")
    args = parser.parse_args()
    options = vars(args)
    encoded = options.pop("use_utf8_base64")
    try:
        if encoded is not None:
            if not 0 < len(encoded) <= 2732:
                raise ValueError("invalid intended-use encoding")
            decoded = base64.b64decode(encoded, validate=True)
            if base64.b64encode(decoded).decode("ascii") != encoded:
                raise ValueError("invalid intended-use encoding")
            options["scope"] = decoded.decode("utf-8")
        print(json.dumps(prepare(**options), ensure_ascii=False))
    except (binascii.Error, UnicodeError):
        parser.error("invalid intended-use encoding")
    except (OSError, ValueError) as exc:
        parser.error(str(exc))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
