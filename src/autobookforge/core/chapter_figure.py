"""Prepare one caller-selected chapter illustration from already supplied PNG bytes."""

import json
import os
from pathlib import Path
import re
import stat
from dataclasses import dataclass
from hashlib import sha256
from html import escape
from io import BytesIO

from PIL import Image

from .splitter import BookSplit


_FIGURE_PATH = "images/figure-001.png"
_PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
_MAX_PNG_BYTES = 8 * 1024 * 1024
_MAX_MANIFEST_BYTES = 16 * 1024
_MAX_COLLECTION_BYTES = 16 * 1024 * 1024
_MAX_IMAGE_PIXELS = 16_000_000
_MAX_COLLECTION_PIXELS = 24_000_000
_COLLECTION_SCHEMA = "autobookforge.chapter-figures.v1"
_PNG_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,79}\.png", re.IGNORECASE | re.ASCII)


@dataclass(frozen=True)
class InlineFigureSpec:
    """The caller supplies exact selected image bytes, digest, and authored text.

    The digest pins those bytes; it does not verify copyright or permission.
    """

    chapter_index: int
    after_paragraph: str | None
    png: bytes
    sha256: str
    alt: str
    caption: str
    chapter_title: str | None = None


@dataclass(frozen=True)
class InlineFigureCollection:
    figures: tuple[InlineFigureSpec, ...]


def _read_local_file(path: Path, limit: int) -> bytes:
    def ordinary(info: os.stat_result) -> bool:
        return stat.S_ISREG(info.st_mode) and not (
            getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
        )

    before = path.lstat()
    if not ordinary(before):
        raise ValueError("Inline figure inputs must be ordinary files, not links or reparse points.")
    if before.st_size > limit:
        raise ValueError("Inline figure input is too large.")
    with path.open("rb") as stream:
        opened = os.fstat(stream.fileno())
        if not ordinary(opened) or not os.path.samestat(before, opened):
            raise ValueError("Inline figure input changed while being opened.")
        if opened.st_size > limit:
            raise ValueError("Inline figure input is too large.")
        # Size the common-case read from the actual descriptor, not the ceiling.
        requested = opened.st_size + 1
        data = stream.read(requested)
        if len(data) > limit:
            raise ValueError("Inline figure input is too large.")
        if len(data) < requested:
            return data

        # The file grew after fstat. Continue to EOF without ever reading more
        # than limit + 1 bytes in total, including the overflow sentinel.
        grown = bytearray(data)
        while True:
            chunk = stream.read(min(64 * 1024, limit + 1 - len(grown)))
            if not chunk:
                return bytes(grown)
            if len(grown) + len(chunk) > limit:
                raise ValueError("Inline figure input is too large.")
            grown.extend(chunk)


def load_inline_figure(path: str | os.PathLike[str]) -> InlineFigureSpec | InlineFigureCollection:
    """Load an explicit UTF-8 JSON manifest and its adjacent PNG from local files."""
    if os.fspath(path).startswith(("\\\\", "//")):
        raise ValueError("Inline figure manifest must be a local file.")
    manifest = Path(path)
    if manifest.suffix.lower() != ".json":
        raise ValueError("Inline figure manifest must be a .json file.")

    def unique_fields(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError(f"Inline figure manifest has a duplicate key: {key!r}.")
            fields[key] = value
        return fields

    try:
        fields = json.loads(_read_local_file(manifest, _MAX_MANIFEST_BYTES).decode("utf-8"),
                            object_pairs_hook=unique_fields)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Inline figure manifest must be valid UTF-8 JSON.") from exc
    if isinstance(fields, dict) and ("schema" in fields or "figures" in fields):
        if (fields.keys() != {"schema", "figures"} or fields["schema"] != _COLLECTION_SCHEMA
                or not isinstance(fields["figures"], list) or not 2 <= len(fields["figures"]) <= 8):
            raise ValueError("Figure collection requires exactly its version and 2–8 figure records.")
        figures = []
        remaining = _MAX_COLLECTION_BYTES
        names: set[str] = set()
        for row in fields["figures"]:
            name = row.get("png") if isinstance(row, dict) else None
            if not isinstance(name, str) or name.casefold() in names:
                raise ValueError("Figure collection requires different adjacent PNG filenames.")
            names.add(name.casefold())
            spec = _load_figure(manifest.parent, row, min(remaining, _MAX_PNG_BYTES))
            figures.append(spec)
            remaining -= len(spec.png)
        collection = InlineFigureCollection(tuple(figures))
        _collection_specs(collection)
        return collection
    return _load_figure(manifest.parent, fields, _MAX_PNG_BYTES)


def _load_figure(folder: Path, fields: object, image_limit: int) -> InlineFigureSpec:
    common = {"chapter_index", "png", "sha256", "alt", "caption"}
    if not isinstance(fields, dict) or not (
        fields.keys() == common | {"after_paragraph"}
        or (fields.keys() == common | {"placement", "chapter_title"} and fields["placement"] == "chapter_opener")
    ):
        raise ValueError("Inline figure manifest requires the exact paragraph or chapter opener fields.")
    fields = dict(fields)
    if "placement" in fields:
        del fields["placement"]
        if not _exact_line(fields["chapter_title"]):
            raise ValueError("Chapter opener requires the exact rendered chapter title.")
        _text(fields["chapter_title"], "chapter title")
        fields["after_paragraph"] = None
    elif not _exact_line(fields["after_paragraph"]):
        raise ValueError("Inline figure requires an exact rendered paragraph.")
    if (
        type(fields["chapter_index"]) is not int or fields["chapter_index"] < 0
        or not all(isinstance(fields[key], str) for key in ("png", "sha256", "alt", "caption"))
        or not _PNG_NAME.fullmatch(fields["png"])
        or not re.fullmatch(r"[0-9a-f]{64}", fields["sha256"])
    ):
        raise ValueError("Inline figure manifest requires a chapter index, an adjacent PNG filename, and a lowercase SHA-256.")
    _text(fields["alt"], "alt text")
    _text(fields["caption"], "caption")
    fields["png"] = _read_local_file(folder / fields["png"], image_limit)
    _check_pin(fields["png"], fields["sha256"])
    return InlineFigureSpec(**fields)


def _check_pin(data: bytes, digest: str) -> None:
    if (
        not isinstance(data, bytes) or len(data) > _MAX_PNG_BYTES
        or not data.startswith(_PNG_SIGNATURE) or sha256(data).hexdigest() != digest
    ):
        raise ValueError("Inline figure requires pinned PNG bytes (at most 8 MiB).")


def _text(text: str, name: str) -> str:
    if (
        not isinstance(text, str) or not text.strip() or len(text) > 512
        or any(not (" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000") for c in text)
    ):
        raise ValueError(f"Inline figure {name} must be nonblank, single-line XML text (up to 512 characters).")
    return escape(text, quote=True)


def _exact_line(value: object) -> bool:
    return isinstance(value, str) and bool(value) and value == value.strip() and "\r" not in value and "\n" not in value


def _prepare_figure_details(book: BookSplit, spec: InlineFigureSpec, image_path: str,
                            pixel_limit: int) -> tuple[tuple[int | None, str], int]:
    chapters = [chapter for chapter in book.chapters if chapter.index == spec.chapter_index]
    if type(spec.chapter_index) is not int or len(chapters) != 1:
        raise ValueError("Inline figure requires one exact chapter index.")
    chapter = chapters[0]
    if spec.chapter_title is not None:
        if spec.after_paragraph is not None or not _exact_line(spec.chapter_title):
            raise ValueError("Chapter opener requires an exact title instead of a paragraph.")
        _text(spec.chapter_title, "chapter title")
        if chapter.title.strip() != spec.chapter_title:
            raise ValueError("Chapter opener title does not match its selected chapter.")
        location = None
    else:
        rows = [i for i, line in enumerate(chapter.content.split("\n"))
                if line.strip() and line.strip() == spec.after_paragraph]
        if len(rows) != 1:
            raise ValueError("Inline figure requires one exact, unique rendered paragraph in its selected chapter.")
        location = rows[0]
    alt = _text(spec.alt, "alt text")
    caption = _text(spec.caption, "caption")

    data = spec.png
    _check_pin(data, spec.sha256)
    try:
        with Image.open(BytesIO(data), formats=("PNG",)) as image:
            width, height = image.size
            if (
                max(width, height) > 8192 or width * height > min(_MAX_IMAGE_PIXELS, pixel_limit)
                or getattr(image, "is_animated", False) or image.get_format_mimetype() == "image/apng"
            ):
                raise ValueError("Inline figure must be a static PNG within the dimension and pixel limits.")
            image.verify()
        with Image.open(BytesIO(data), formats=("PNG",)) as image:
            image.load()
    except (OSError, SyntaxError, Image.DecompressionBombError) as exc:
        raise ValueError("Inline figure contains invalid PNG data.") from exc

    fallback_width = min(width, 216)
    markup = (
        f'<figure class="abf-chapter-figure"><img src="{image_path}" alt="{alt}" width="{fallback_width}" />'
        f'<figcaption>{caption}</figcaption></figure>'
    )
    return (location, markup), width * height


def _prepare_figure(book: BookSplit, spec: InlineFigureSpec) -> tuple[int | None, str]:
    return _prepare_figure_details(book, spec, _FIGURE_PATH, _MAX_IMAGE_PIXELS)[0]


def _collection_specs(collection: InlineFigureCollection) -> tuple[InlineFigureSpec, ...]:
    specs = collection.figures
    if not isinstance(specs, tuple) or not 2 <= len(specs) <= 8 or any(
        not isinstance(spec, InlineFigureSpec) or type(spec.chapter_index) is not int or spec.chapter_index < 0
        or not isinstance(spec.png, bytes) or not isinstance(spec.sha256, str) for spec in specs
    ):
        raise ValueError("Figure collection requires 2–8 typed chapter figures.")
    if len({spec.chapter_index for spec in specs}) != len(specs):
        raise ValueError("Figure collection accepts just one figure per selected chapter.")
    if len({spec.sha256 for spec in specs}) != len(specs):
        raise ValueError("Figure collection requires different pinned images.")
    if sum(len(spec.png) for spec in specs) > _MAX_COLLECTION_BYTES:
        raise ValueError("Figure collection exceeds the 16 MiB total PNG limit.")
    return tuple(sorted(specs, key=lambda spec: spec.chapter_index))


def figures_are_openers(selection: InlineFigureSpec | InlineFigureCollection) -> bool:
    """Keep the ordinary single selection, or look at every selected chapter figure."""
    specs = _collection_specs(selection) if isinstance(selection, InlineFigureCollection) else (selection,)
    return all(spec.chapter_title is not None for spec in specs)


def prepare_figures(book: BookSplit, selection: InlineFigureSpec | InlineFigureCollection) -> tuple[
    tuple[InlineFigureSpec, str, str, tuple[int | None, str]], ...
]:
    """Validate all assets and positions before export; paths follow chapter order."""
    if isinstance(selection, InlineFigureSpec):
        return ((selection, _FIGURE_PATH, "chapter_figure", _prepare_figure(book, selection)),)
    if not isinstance(selection, InlineFigureCollection):
        raise ValueError("Expected a chapter figure or a chapter figure collection.")
    output = []
    remaining = _MAX_COLLECTION_PIXELS
    for number, spec in enumerate(_collection_specs(selection), 1):
        path = f"images/figure-{number:03d}.png"
        placement, pixels = _prepare_figure_details(book, spec, path, remaining)
        remaining -= pixels
        output.append((spec, path, f"chapter_figure_{number:03d}", placement))
    return tuple(output)
