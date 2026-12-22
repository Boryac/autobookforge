"""Exact bounded reflowable lesson input from one explicitly uploaded PNG bag."""
import json
from pathlib import Path
import re
from struct import unpack
from tempfile import TemporaryDirectory

from ..core.illustrated_lesson import IllustratedLesson, load_illustrated_lesson

LESSON_MANIFEST_LIMIT = 16 * 1024
LESSON_PNG_LIMIT = 2 * 1024 * 1024
LESSON_PIXEL_LIMIT = 4_000_000
_PNG_HEADER = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"
_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9_-]{0,79}\.png", re.I | re.ASCII)
_RESERVED = re.compile(r"(?:con|prn|aux|nul|(?:com|lpt)[0-9])", re.I | re.ASCII)


def _unique(pairs):
    value = {}
    for key, item in pairs:
        if key in value:
            raise ValueError("Duplicate illustrated lesson field.")
        value[key] = item
    return value


def _read(stream, limit):
    data = stream.read(limit + 1)
    if type(data) is not bytes or not 0 < len(data) <= limit:
        raise ValueError("Lesson attachment outside bounds.")
    return data


def read_uploaded_illustrated_lesson(
    manifest, png, *, formats, vertical, llm, page_ornament, other_manifest,
) -> IllustratedLesson:
    if other_manifest or formats != ["epub"] or vertical or llm or page_ornament == "segment":
        raise ValueError("亲子阅读选段仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，不与其他清单合用。")
    try:
        if manifest is None or png is None:
            raise ValueError("Choose the declared manifest and PNG together.")
        plan_name, plan_stream = manifest
        png_name, png_stream = png
        if (not isinstance(plan_name, str) or len(plan_name) > 160 or not plan_name.lower().endswith(".json")
                or not isinstance(png_name, str) or not _NAME.fullmatch(png_name)
                or _RESERVED.fullmatch(png_name.rsplit(".",1)[0])):
            raise ValueError("Choose the exact portable PNG basename.")
        # Uploaded manifest label is not used as a path; local names are privately owned.
        raw = _read(plan_stream, LESSON_MANIFEST_LIMIT)
        declaration = json.loads(raw.decode("utf-8"), object_pairs_hook=_unique)
        if type(declaration) is not dict or declaration.get("png") != png_name:
            raise ValueError("PNG must be the exact declaration member.")
        image = _read(png_stream, LESSON_PNG_LIMIT)
        if not image.startswith(_PNG_HEADER) or len(image) < 24:
            raise ValueError("Expected a PNG header.")
        width, height = unpack(">II", image[16:24])
        if not 1 <= width <= 8192 or not 1 <= height <= 8192 or width * height > LESSON_PIXEL_LIMIT:
            raise ValueError("Lesson PNG exceeds Web pixel limits.")
        with TemporaryDirectory(prefix="abf-web-lesson-") as scratch:
            root = Path(scratch)
            local = root / "manifest.json"
            local.write_bytes(raw)
            (root / png_name).write_bytes(image)
            return load_illustrated_lesson(local)
    except (OSError, ValueError, RecursionError):
        raise ValueError("亲子阅读清单或 PNG 无效。请核对文件名、SHA-256、画幅及大小限制。") from None
