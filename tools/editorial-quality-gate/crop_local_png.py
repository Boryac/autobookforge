"""Create a fresh, exact-pixel PNG crop and local provenance. No fetches or image licensing decisions."""

import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import re
import stat
import sys

from PIL import Image

MAX_SOURCE_BYTES = 16 * 1024 * 1024
MAX_PIXELS = 4_000_000
MAX_AXIS = 8192


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def is_linklike(info):
    return stat.S_ISLNK(info.st_mode) or bool(
        getattr(info, "st_file_attributes", 0) & getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0)
    )


def local_path(path):
    path = Path(path).absolute()
    if any(part in {".", ".."} for part in path.parts[1:]):
        raise ValueError("choose an explicit ordinary local path without parent traversal")
    if os.name == "nt":
        import ctypes
        if not re.fullmatch(r"[A-Za-z]:", path.drive) or ctypes.windll.kernel32.GetDriveTypeW(path.anchor) != 3:
            raise ValueError("choose a fixed local volume; remote paths are unsupported")
        reserved = r"CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|COM[1-9¹²³]|LPT[1-9¹²³]"
        for part in path.parts[1:]:
            if ":" in part or part.endswith((".", " ")) or re.fullmatch(reserved, part.split(".")[0], re.I):
                raise ValueError("choose an ordinary filename, not an alternate stream or device alias")
    return path


def ordinary_path(path, *, file=False):
    path = local_path(path)
    walking = Path(path.anchor)
    for index, part in enumerate(path.parts[1:]):
        walking = walking / part
        info = walking.lstat()
        last_file = file and index == len(path.parts) - 2
        if is_linklike(info) or not (stat.S_ISREG(info.st_mode) if last_file else stat.S_ISDIR(info.st_mode)):
            raise ValueError("links, reparse points and special files are not supported")
    if file and path == Path(path.anchor):
        raise ValueError("choose an ordinary PNG file")
    return path


def read_selected(source):
    source = ordinary_path(source, file=True)
    first = source.lstat()
    if not 1 <= first.st_size <= MAX_SOURCE_BYTES:
        raise ValueError("source exceeds the local PNG byte limit")
    flags = os.O_RDONLY | getattr(os, "O_BINARY", 0) | getattr(os, "O_NOFOLLOW", 0)
    with os.fdopen(os.open(source, flags), "rb") as stream:
        held = os.fstat(stream.fileno())
        if ((held.st_dev, held.st_ino) != (first.st_dev, first.st_ino)
                or is_linklike(held) or not stat.S_ISREG(held.st_mode)):
            raise ValueError("source changed while opening")
        data = stream.read(MAX_SOURCE_BYTES + 1)
        if len(data) != held.st_size or len(data) > MAX_SOURCE_BYTES:
            raise ValueError("source changed while reading or exceeds its byte limit")
    return data


def require_supported_chunks(raw):
    if (len(raw) < 33 or raw[:16] != b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"
            or raw[24] != 8 or raw[25] not in (2, 6)):
        raise ValueError("only true 8-bit RGB/RGBA PNG is supported")
    blocked = {b"acTL", b"eXIf", b"iCCP", b"gAMA", b"cHRM", b"tRNS", b"cICP"}
    offset = 8
    while offset + 12 <= len(raw):
        size = int.from_bytes(raw[offset:offset + 4], "big")
        kind = raw[offset + 4:offset + 8]
        offset += 12 + size
        if offset > len(raw):
            break
        if kind in blocked:
            raise ValueError("animation, EXIF or nonstandard color/transparency metadata is unsupported")
        if kind == b"IEND" and size == 0 and offset == len(raw):
            return
    raise ValueError("source PNG has an invalid chunk structure")


def prepare_png(raw, expected, box):
    if not re.fullmatch(r"[0-9a-f]{64}", expected) or sha256(raw) != expected:
        raise ValueError("source SHA-256 does not match the previously selected PNG")
    x, y, width, height = box
    if min(x, y) < 0 or min(width, height) < 1:
        raise ValueError("crop origin must be nonnegative and both dimensions positive")
    require_supported_chunks(raw)
    with Image.open(io.BytesIO(raw), formats=["PNG"]) as original:
        # Fail before pixel expansion or any path writes.
        sw, sh = original.size
        if sw > MAX_AXIS or sh > MAX_AXIS or sw * sh > MAX_PIXELS:
            raise ValueError("source PNG exceeds the supported pixel budget")
        if original.n_frames != 1 or original.mode not in {"RGB", "RGBA"} or original.getexif():
            raise ValueError("only static RGB/RGBA PNG without EXIF is supported")
        if original.info.keys() & {"icc_profile", "gamma", "chromaticity", "transparency"}:
            raise ValueError("source uses color or transparency information this exact crop cannot safely drop")
        if x + width > sw or y + height > sh or (x, y, width, height) == (0, 0, sw, sh):
            raise ValueError("choose an in-bounds crop smaller than the full image")
        original.load()
        cropped = Image.new(original.mode, (width, height))
        cropped.paste(original.crop((x, y, x + width, y + height)))
    out = io.BytesIO()
    cropped.save(out, format="PNG", compress_level=9)
    variant = out.getvalue()
    if len(variant) > MAX_SOURCE_BYTES:
        raise ValueError("derived PNG exceeds the output byte limit")
    return variant, {
        "schema_version": 1, "operation": "exact_local_png_crop",
        "source": {"sha256": expected, "bytes": len(raw), "pixels": [sw, sh]},
        "crop": {"x": x, "y": y, "width": width, "height": height, "origin": "top_left"},
        "variant": {"file": "variant.png", "sha256": sha256(variant), "bytes": len(variant),
                    "pixels": [width, height], "mode": cropped.mode},
        "metadata_copied": False, "resampled": False, "license_verified": False,
        "publication_approved": False,
    }


def write_new(path, data):
    with path.open("xb") as stream:
        stream.write(data)
        stream.flush()
        os.fsync(stream.fileno())


def create_variant(source, expected, box, destination):
    target = local_path(destination)
    ordinary_path(target.parent)
    if os.path.lexists(target):
        raise ValueError("output already exists; choose a new directory")
    asset, provenance = prepare_png(read_selected(source), expected, box)
    serialized = (json.dumps(provenance, sort_keys=True, indent=2) + "\n").encode("utf-8")
    ordinary_path(target.parent)
    target.mkdir()
    try:
        write_new(target / "variant.png", asset)
        write_new(target / "provenance.json", serialized)
    except OSError:
        # Do not delete, recursively clean, or reuse a chosen destination.
        # Recovery is a fresh directory selected by the operator.
        try:
            write_new(target / "INCOMPLETE", b"PNG variant creation did not finish. Do not distribute this directory.\n")
        except OSError:
            pass
        raise
    return provenance


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--source-sha256", required=True)
    parser.add_argument("--crop", type=int, nargs=4, metavar=("X", "Y", "WIDTH", "HEIGHT"), required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        provenance = create_variant(args.source, args.source_sha256, tuple(args.crop), args.out)
    except (ValueError, OSError, Image.DecompressionBombError) as error:
        print(f"PNG crop did not finish: {error}", file=sys.stderr)
        return 1
    print(json.dumps(provenance, sort_keys=True, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
