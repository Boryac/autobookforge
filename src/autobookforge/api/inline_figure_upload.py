"""Exact bounded reflowable lesson input from one explicitly uploaded PNG bag."""
import json
from pathlib import Path
import re
from struct import unpack
from tempfile import TemporaryDirectory

from ..core.chapter_figure import InlineFigureCollection, InlineFigureSpec, load_inline_figure
from ..core.figure_index import FIGURE_INDEX_MAX_BYTES, parse_figure_index

FIGURE_MANIFEST_LIMIT = 16 * 1024
FIGURE_PNG_LIMIT = 2 * 1024 * 1024
FIGURE_PIXEL_LIMIT = 4_000_000
COLLECTION_PNG_LIMIT = 8 * 1024 * 1024
_PNG_HEADER = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"
_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9_-]{0,79}\.png", re.I | re.ASCII)
_RESERVED = re.compile(r"(?:con|prn|aux|nul|(?:com|lpt)[0-9])", re.I | re.ASCII)


def _unique(pairs):
    value = {}
    for key, item in pairs:
        if key in value:
            raise ValueError("Duplicate chapter figure field.")
        value[key] = item
    return value


def _read(stream, limit):
    data = stream.read(limit + 1)
    if type(data) is not bytes or not 0 < len(data) <= limit:
        raise ValueError("Figure attachment outside bounds.")
    return data


def _portable_png(name):
    return isinstance(name, str) and _NAME.fullmatch(name) and not _RESERVED.fullmatch(name.rsplit(".", 1)[0])


def _read_png(stream, limit):
    image = _read(stream, min(FIGURE_PNG_LIMIT, limit))
    if not image.startswith(_PNG_HEADER) or len(image) < 24:
        raise ValueError("Expected a PNG header.")
    width, height = unpack(">II", image[16:24])
    if not 1 <= width <= 8192 or not 1 <= height <= 8192 or width * height > FIGURE_PIXEL_LIMIT:
        raise ValueError("Figure PNG exceeds Web pixel limits.")
    return image


def read_uploaded_inline_figure(
    manifest, png, *, formats, vertical, llm, page_ornament, other_manifest,
) -> InlineFigureSpec:
    if other_manifest or formats != ["epub"] or vertical or llm or page_ornament == "segment":
        raise ValueError("章节插图选段仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，不与其他清单合用。")
    try:
        if manifest is None or png is None:
            raise ValueError("Choose the declared manifest and PNG together.")
        plan_name, plan_stream = manifest
        png_name, png_stream = png
        if (not isinstance(plan_name, str) or len(plan_name) > 160 or not plan_name.lower().endswith(".json")
                or not _portable_png(png_name)):
            raise ValueError("Choose the exact portable PNG basename.")
        # Uploaded manifest label is not used as a path; local names are privately owned.
        raw = _read(plan_stream, FIGURE_MANIFEST_LIMIT)
        declaration = json.loads(raw.decode("utf-8"), object_pairs_hook=_unique)
        if type(declaration) is not dict or declaration.get("png") != png_name:
            raise ValueError("PNG must be the exact declaration member.")
        image = _read_png(png_stream, FIGURE_PNG_LIMIT)
        with TemporaryDirectory(prefix="abf-web-figure-") as scratch:
            root = Path(scratch)
            local = root / "manifest.json"
            local.write_bytes(raw)
            (root / png_name).write_bytes(image)
            result = load_inline_figure(local)
            if not isinstance(result, InlineFigureSpec):
                raise ValueError("Choose a single chapter figure declaration.")
            return result
    except (OSError, ValueError, RecursionError):
        raise ValueError("章节插图清单或 PNG 无效。请核对文件名、SHA-256、画幅及大小限制。") from None



def read_uploaded_figure_collection(
    manifest, pngs, index, *, formats, vertical, llm, correct_level, page_ornament, other_manifest,
):
    """Bind a declared collection and optional ordered index; never fetch assets."""
    if (other_manifest or formats != ["epub"] or vertical or llm or correct_level != 0
            or page_ornament.strip().lower() == "segment"):
        raise ValueError("插图集合仅支持独立横排 EPUB，请关闭纠错、LLM 和分节页饰，不要混用清单。")
    try:
        if manifest is None or not 2 <= len(pngs) <= 8:
            raise ValueError("Choose one collection manifest and two to eight images.")
        label, stream = manifest
        if not _local_json_label(label):
            raise ValueError("Choose a local collection JSON.")
        raw = _read(stream, FIGURE_MANIFEST_LIMIT)
        declaration = json.loads(raw.decode("utf-8"), object_pairs_hook=_unique)
        rows = declaration.get("figures") if type(declaration) is dict else None
        if type(rows) is not list or len(rows) != len(pngs):
            raise ValueError("The PNG count must match the exact native collection.")
        expected = [row.get("png") if type(row) is dict else None for row in rows]
        names = [name for name, _ in pngs]
        if (not all(_portable_png(name) for name in expected + names)
                or len({name.casefold() for name in names}) != len(names)
                or len(set(expected)) != len(expected) or set(names) != set(expected)):
            raise ValueError("The exact declared PNG basenames are required, without any extras.")
        selection = None
        if index is not None:
            index_label, index_stream = index
            if not _local_json_label(index_label):
                raise ValueError("Choose a local figure index JSON.")
            selection = parse_figure_index(_read(index_stream, FIGURE_INDEX_MAX_BYTES))
        with TemporaryDirectory(prefix="abf-web-figure-collection-") as scratch:
            root = Path(scratch)
            local = root / "manifest.json"
            local.write_bytes(raw)
            remaining = COLLECTION_PNG_LIMIT
            for name, image_stream in pngs:
                image = _read_png(image_stream, remaining)
                (root / name).write_bytes(image)
                remaining -= len(image)
            result = load_inline_figure(local)
            if not isinstance(result, InlineFigureCollection):
                raise ValueError("Expected the native collection schema.")
            return result, selection
    except (OSError, ValueError, RecursionError):
        raise ValueError("插图集合或目录清单无效，请核对 PNG 文件名、SHA-256、像素及大小限制。") from None


def _local_json_label(name):
    return (isinstance(name, str) and len(name) <= 160 and name.lower().endswith(".json")
            and not any(ord(char) < 32 or char in '<>:"/\\|?*' for char in name))
