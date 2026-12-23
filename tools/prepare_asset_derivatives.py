"""Prepare an explicit batch of static local PNG derivatives; no permission inference."""
import argparse
from contextlib import nullcontext
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import re
import stat

from PIL import Image, __version__ as PILLOW_VERSION

from check_publisher_asset import unique_fields
from prepare_registered_figure import DIGEST, leaf, read_regular

SCHEMA = "autobookforge.asset-derivatives.v1"
MAX_FILE_BYTES = 8 * 1024 * 1024
MAX_SOURCE_BYTES = 16 * 1024 * 1024
MAX_RENDER_BYTES = 12 * 1024 * 1024
MAX_RENDER_FILE = 4 * 1024 * 1024
MAX_SOURCE_PIXELS = 12_000_000
MAX_TOTAL_PIXELS = 32_000_000
MAX_RENDER_PIXELS = 4_000_000
FIELDS = {"source", "source_sha256", "crop", "resize_width", "output"}
FIT_FIELDS = {"source", "source_sha256", "operation", "fit_box", "output"}
MATTE_FIELDS = FIT_FIELDS | {"matte_rgb"}


def _fit_size(source_width, source_height, max_width, max_height):
    if source_width <= max_width and source_height <= max_height:
        return source_width, source_height
    if source_width * max_height >= source_height * max_width:
        return max_width, max(1, (2 * source_height * max_width + source_width) // (2 * source_width))
    return max(1, (2 * source_width * max_height + source_height) // (2 * source_height)), max_height


def valid_matte(value):
    return (type(value) is list and len(value) == 3
            and all(type(channel) is int and 0 <= channel <= 255 for channel in value))


def _opaque_matte(render, color):
    result = Image.new("RGB", render.size, tuple(color))
    with render.getchannel("A") as alpha:
        result.paste(render, (0,0), alpha)
    return result


def _mode_context(image, mode):
    return nullcontext(image) if image.mode == mode else image.convert(mode)


def _render(row, original, pixels_left):
    fit = "operation" in row
    flatten = row.get("operation") == "flatten-fit"
    if ("matte_rgb" in row) != flatten or (flatten and not valid_matte(row["matte_rgb"])):
        raise ValueError("flatten-fit needs exactly three explicit 8-bit matte_rgb channels.")
    if fit:
        bounds = row["fit_box"]
        if (row["operation"] not in ("fit", "grayscale-fit", "flatten-fit") or not isinstance(bounds, list) or len(bounds) != 2
                or any(type(value) is not int or not 1 <= value <= 4096 for value in bounds)):
            raise ValueError("fit needs a [width, height] pixel box from 1 to 4096")
    else:
        box, width = row["crop"], row["resize_width"]
        if (not isinstance(box, list) or len(box) != 4 or any(type(v) is not int for v in box)
                or type(width) is not int or not 1 <= width <= 4096):
            raise ValueError("crop needs four integer coordinates and resize_width needs 1–4096")
    try:
        with Image.open(BytesIO(original), formats=("PNG", "JPEG")) as check:
            source_size = check.size
            expected_format = "PNG" if Path(row["source"]).suffix.lower() == ".png" else "JPEG"
            if check.format != expected_format:
                raise ValueError("source filename does not match decoded image format")
            if (max(source_size) > 8192 or source_size[0] * source_size[1] > min(MAX_SOURCE_PIXELS, pixels_left)
                    or getattr(check, "is_animated", False) or check.get_format_mimetype() == "image/apng"):
                raise ValueError("source must be a bounded static PNG or JPEG")
            if flatten and ("icc_profile" in check.info
                            or ("srgb" not in check.info and {"gamma","chromaticity"} & check.info.keys())):
                raise ValueError("Unsupported input color profile for explicit matte; select a verified sRGB derivative.")
            if fit:
                width, height = _fit_size(*source_size, *bounds)
            else:
                x0, y0, x1, y1 = box
                if not (0 <= x0 < x1 <= source_size[0] and 0 <= y0 < y1 <= source_size[1]):
                    raise ValueError("crop exceeds source bounds")
                crop_w, crop_h = x1 - x0, y1 - y0
                height = max(1, (2 * crop_h * width + crop_w) // (2 * crop_w))
                if width > crop_w:
                    raise ValueError("derivative would upscale the crop")
            if height > 4096 or width * height > MAX_RENDER_PIXELS:
                raise ValueError("derivative exceeds render bounds")
            check.verify()
        with Image.open(BytesIO(original), formats=("PNG", "JPEG")) as image:
            if image.getexif().get(274, 1) != 1:
                raise ValueError("source EXIF orientation is not upright; review and re-pin an upright image")
            use_alpha = image.mode in ("RGBA", "LA", "PA") or "transparency" in image.info
            if flatten and not use_alpha:
                raise ValueError("flatten-fit requires a source with actual transparency.")
            mode = "RGBA" if use_alpha else "RGB"
            region_context = nullcontext(image) if fit else image.crop(tuple(box))
            with region_context as source, _mode_context(source, mode) as region:
                if flatten:
                    with region.getchannel("A") as alpha:
                        if alpha.getextrema()[0] == 255:
                            raise ValueError("flatten-fit requires a source with actual transparency.")
                with region.resize((width, height), Image.Resampling.LANCZOS) as render:
                    grayscale = row.get("operation") == "grayscale-fit"
                    output_mode = "LA" if use_alpha else "L"
                    if flatten:
                        final_context = _opaque_matte(render, row["matte_rgb"])
                    else:
                        final_context = render.convert(output_mode) if grayscale else nullcontext(render)
                    with final_context as final:
                        final.info.clear()
                        with BytesIO() as output:
                            final.save(output, format="PNG", compress_level=6)
                            derivative = output.getvalue()
    except (OSError, SyntaxError, Image.DecompressionBombError) as exc:
        raise ValueError("cannot decode a bounded static PNG or JPEG") from exc
    if len(derivative) > MAX_RENDER_FILE:
        raise ValueError("PNG derivative exceeds 4 MiB")
    operation = {"operation": row["operation"], "fit_box": bounds} if fit else {"crop": box}
    if flatten:
        operation["matte_rgb"] = row["matte_rgb"]
    return derivative, dict(source_size=list(source_size), **operation, resize=[width, height],
                            resize_method="lanczos", derivative_sha256=sha256(derivative).hexdigest())


def prepare(manifest, output):
    manifest = Path(manifest)
    if str(manifest).startswith(("\\\\", "//")) or not leaf(manifest.name) or manifest.suffix.lower() != ".json":
        raise ValueError("manifest must be a local named JSON file")
    folder = manifest.absolute().parent
    if any(p.is_symlink() or (getattr(p.lstat(), "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT)
           for p in (folder, *folder.parents)):
        raise ValueError("asset folder must not use a symbolic link or reparse point")
    if not isinstance(output, str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,63}", output, flags=re.ASCII):
        raise ValueError("output must be a new adjacent directory name")
    destination = folder / output
    if destination.exists() or destination.is_symlink():
        raise FileExistsError(destination)
    raw = read_regular(manifest, 16 * 1024)
    spec = json.loads(raw.decode("utf8"), object_pairs_hook=unique_fields)
    if (not isinstance(spec, dict) or set(spec) != {"schema", "assets"} or spec["schema"] != SCHEMA
            or not isinstance(spec["assets"], list) or not 1 <= len(spec["assets"]) <= 4):
        raise ValueError("manifest must explicitly select 1–4 records")
    prepared = []
    names = set()
    source_remaining, pixels_left, render_remaining = MAX_SOURCE_BYTES, MAX_TOTAL_PIXELS, MAX_RENDER_BYTES
    for row in spec["assets"]:
        if (not isinstance(row, dict) or set(row) not in (FIELDS, FIT_FIELDS, MATTE_FIELDS) or not leaf(row["source"]) or not leaf(row["output"])
                or Path(row["source"]).suffix.lower() not in {".png", ".jpg", ".jpeg"}
                or Path(row["output"]).suffix.lower() != ".png"
                or row["output"].casefold() in names
                or not isinstance(row["source_sha256"], str) or not DIGEST.fullmatch(row["source_sha256"])):
            raise ValueError("invalid source filename, SHA-256, or duplicate/invalid derivative name")
        names.add(row["output"].casefold())
        original = read_regular(folder / row["source"], min(MAX_FILE_BYTES, source_remaining))
        if sha256(original).hexdigest() != row["source_sha256"]:
            raise ValueError("pinned source digest mismatch")
        derivative, record = _render(row, original, pixels_left)
        source_remaining -= len(original)
        pixels_left -= record["source_size"][0] * record["source_size"][1]
        render_remaining -= len(derivative)
        if render_remaining < 0:
            raise ValueError("batch PNG derivatives exceed 12 MiB")
        prepared.append((row["output"], derivative, dict(source=row["source"], source_sha256=row["source_sha256"],
                                                         output=row["output"], **record)))
    receipt = dict(schema="autobookforge.asset-derivative-receipt.v1", manifest_sha256=sha256(raw).hexdigest(),
                   renderer="Pillow " + PILLOW_VERSION, assets=[record for _, _, record in prepared],
                   publication_approved=False)
    destination.mkdir()
    for name, derivative, _ in prepared:
        with (destination / name).open("xb") as stream:
            stream.write(derivative)
    with (destination / "receipt.json").open("xb") as stream:
        stream.write((json.dumps(receipt, ensure_ascii=False, indent=2) + "\n").encode("utf8"))
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest")
    parser.add_argument("output", help="new adjacent directory name")
    args = parser.parse_args()
    try:
        print(json.dumps(prepare(args.manifest, args.output), ensure_ascii=False))
    except (OSError, ValueError, RecursionError) as exc:
        parser.error(str(exc))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
