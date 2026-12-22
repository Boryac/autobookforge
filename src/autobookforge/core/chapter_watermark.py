"""Explicitly placed, decorative chapter header PNG; never a source of display text."""
from dataclasses import dataclass
from hashlib import sha256
from io import BytesIO
import json
import os
from pathlib import Path
import re

from PIL import Image

from .chapter_figure import _PNG_NAME, _PNG_SIGNATURE, _exact_line, _read_local_file, _text
from .splitter import BookSplit


WATERMARK_PATH = "images/chapter-watermark-001.png"
WATERMARK_CLASS = "abf-chapter-watermark"
_MAX_BYTES = 4 * 1024 * 1024
_MAX_PIXELS = 8_000_000
_MAX_COLLECTION_BYTES = 10 * 1024 * 1024
_MAX_COLLECTION_PIXELS = 18_000_000
_COLLECTION_SCHEMA = "autobookforge.chapter-watermarks.v1"

# The image path is internal, immutable and intentionally unrelated to the supplied filename.
WATERMARK_CSS = """
.abf-chapter-watermark {
  position: relative;
  z-index: 0;
  box-sizing: border-box;
  margin: 0 auto 1.15em;
  padding: 1rem 16px;
  min-height: 7rem;
  max-width: 47rem;
  color: #1F2220;
  background-color: #FBFAF7;
  color-scheme: light dark;
  color: CanvasText;
  background-color: Canvas;
}

.abf-chapter-watermark::before {
  content: "";
  position: absolute;
  z-index: -1;
  top: 0;
  right: 12px;
  bottom: 0;
  left: 49%;
  background-image: url("../images/chapter-watermark-001.png");
  background-repeat: no-repeat;
  background-position: right center;
  background-size: contain;
  opacity: 0.32;
}

.abf-chapter-watermark > h1[class],
.abf-chapter-watermark > h2[class],
.abf-chapter-watermark > .abf-watermark-credit {
  box-sizing: border-box;
  display: table;
  max-width: 100%;
  margin: 0;
  padding: 0.25em 0.45em;
  overflow-wrap: anywhere;
  text-align: start;
  color: #1F2220;
  background-color: #FBFAF7;
  color: CanvasText;
  background-color: Canvas;
}

.abf-chapter-watermark > h1[class]::before,
.abf-chapter-watermark > h1[class]::after,
.abf-chapter-watermark > h2[class]::before,
.abf-chapter-watermark > h2[class]::after {
  content: none;
}

.abf-chapter-watermark > .abf-watermark-credit {
  margin: 0.45em 0 0;
  text-indent: 0;
  font-size: 0.85em;
}

.abf-chapter-watermark + .chapter-body {
  box-sizing: border-box;
  max-width: 47rem;
  margin-left: auto;
  margin-right: auto;
  padding-left: 16px;
  padding-right: 16px;
  line-height: 1.75;
}

.abf-chapter-watermark + .chapter-body > p + p {
  margin-top: 0.45em;
}

@media (min-width: 600px) {
  .abf-chapter-watermark,
  .abf-chapter-watermark + .chapter-body {
    padding-left: 28px;
    padding-right: 28px;
  }

  .abf-chapter-watermark::before {
    right: 24px;
  }
}
"""


@dataclass(frozen=True)
class ChapterWatermarkSpec:
    chapter_index: int
    chapter_title: str
    png: bytes
    sha256: str
    credit: str


@dataclass(frozen=True)
class ChapterWatermarkCollection:
    watermarks: tuple[ChapterWatermarkSpec, ...]


def _verify_pin(data: bytes, digest: str) -> None:
    if (not isinstance(data, bytes) or len(data) > _MAX_BYTES
            or not data.startswith(_PNG_SIGNATURE) or not isinstance(digest, str)
            or sha256(data).hexdigest() != digest):
        raise ValueError("Chapter watermark requires pinned PNG bytes (at most 4 MiB).")


def load_chapter_watermark(path: str | os.PathLike[str]) -> ChapterWatermarkSpec | ChapterWatermarkCollection:
    """Read one record or a strict bounded collection of adjacent pinned PNGs; no network."""
    manifest = Path(path)
    if os.fspath(path).startswith(("\\\\", "//")) or manifest.suffix.lower() != ".json":
        raise ValueError("Chapter watermark needs a local JSON file.")

    def unique_fields(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate chapter watermark field.")
            fields[key] = value
        return fields

    try:
        fields = json.loads(_read_local_file(manifest, 16 * 1024).decode("utf8"), object_pairs_hook=unique_fields)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Chapter watermark needs valid UTF-8 JSON.") from exc
    if isinstance(fields, dict) and ("schema" in fields or "watermarks" in fields):
        if (fields.keys() != {"schema", "watermarks"} or fields["schema"] != _COLLECTION_SCHEMA
                or not isinstance(fields["watermarks"], list) or not 2 <= len(fields["watermarks"]) <= 4):
            raise ValueError("Watermark collection requires its exact schema and 2–4 individual records.")
        watermarks = []
        remaining = _MAX_COLLECTION_BYTES
        names: set[str] = set()
        for row in fields["watermarks"]:
            name = row.get("png") if isinstance(row, dict) else None
            if not isinstance(name, str) or name.casefold() in names:
                raise ValueError("Each watermark needs a different adjacent PNG filename.")
            names.add(name.casefold())
            spec = _load_watermark(manifest.parent, row, min(_MAX_BYTES, remaining))
            watermarks.append(spec)
            remaining -= len(spec.png)
        collection = ChapterWatermarkCollection(tuple(watermarks))
        _collection_specs(collection)
        return collection
    return _load_watermark(manifest.parent, fields, _MAX_BYTES)


def _load_watermark(folder: Path, fields: object, limit: int) -> ChapterWatermarkSpec:
    if (not isinstance(fields, dict) or fields.keys() != {"chapter_index", "chapter_title", "png", "sha256", "credit"}
            or type(fields["chapter_index"]) is not int or fields["chapter_index"] < 0
            or not _exact_line(fields["chapter_title"])
            or not isinstance(fields["png"], str) or not _PNG_NAME.fullmatch(fields["png"])
            or not isinstance(fields["sha256"], str) or not re.fullmatch("[0-9a-f]{64}", fields["sha256"])):
        raise ValueError("Chapter watermark requires exact fields, a final chapter title and an adjacent PNG filename.")
    _text(fields["chapter_title"], "chapter title")
    _text(fields["credit"], "watermark credit")
    fields = dict(fields)
    fields["png"] = _read_local_file(folder / fields["png"], limit)
    _verify_pin(fields["png"], fields["sha256"])
    return ChapterWatermarkSpec(**fields)


def _prepare_watermark(book: BookSplit, spec: ChapterWatermarkSpec, pixel_limit: int) -> tuple[str, int]:
    """Validate one title and decode one bounded static PNG; return XHTML-escaped credit."""
    if (not isinstance(spec, ChapterWatermarkSpec) or type(spec.chapter_index) is not int
            or spec.chapter_index < 0 or not _exact_line(spec.chapter_title)):
        raise ValueError("Chapter watermark needs one exact chapter index and title.")
    _text(spec.chapter_title, "chapter title")
    chapters = [ch for ch in book.chapters if ch.index == spec.chapter_index]
    count = sum(ch.title.strip() == spec.chapter_title for ch in book.chapters)
    if len(chapters) != 1 or count != 1 or chapters[0].title.strip() != spec.chapter_title:
        raise ValueError("Chapter watermark title is missing, stale or ambiguous.")
    credit = _text(spec.credit, "watermark credit")
    _verify_pin(spec.png, spec.sha256)
    try:
        with Image.open(BytesIO(spec.png), formats=("PNG",)) as image:
            width, height = image.size
            if (max(width, height) > 4096 or width * height > min(_MAX_PIXELS, pixel_limit) or
                    image.is_animated or image.get_format_mimetype() == "image/apng"):
                raise ValueError("Chapter watermark must be a static PNG within its size limits.")
            image.verify()
        with Image.open(BytesIO(spec.png), formats=("PNG",)) as image:
            image.load()
    except (OSError, SyntaxError, Image.DecompressionBombError) as exc:
        raise ValueError("Chapter watermark contains invalid PNG data.") from exc
    return credit, width * height


def prepare_chapter_watermark(book: BookSplit, spec: ChapterWatermarkSpec) -> str:
    """Validate the legacy single watermark and return its XHTML-escaped credit."""
    return _prepare_watermark(book, spec, _MAX_PIXELS)[0]


def _collection_specs(collection: ChapterWatermarkCollection) -> tuple[ChapterWatermarkSpec, ...]:
    specs = collection.watermarks
    if (not isinstance(specs, tuple) or not 2 <= len(specs) <= 4 or any(
        not isinstance(spec, ChapterWatermarkSpec) or type(spec.chapter_index) is not int
        or spec.chapter_index < 0 or not _exact_line(spec.chapter_title)
        or not isinstance(spec.png, bytes) or not isinstance(spec.sha256, str) for spec in specs
    )):
        raise ValueError("Watermark collection requires 2–4 typed chapter records.")
    for attr in ("chapter_index", "chapter_title", "sha256"):
        if len({getattr(spec, attr) for spec in specs}) != len(specs):
            raise ValueError("Watermark collection requires distinct chapter indices, titles and PNGs.")
    if sum(len(spec.png) for spec in specs) > _MAX_COLLECTION_BYTES:
        raise ValueError("Collection exceeds the 10 MiB PNG input budget.")
    return tuple(sorted(specs, key=lambda spec: spec.chapter_index))


PreparedWatermark = tuple[ChapterWatermarkSpec, str, str, str, str]


def prepare_chapter_watermarks(book: BookSplit, selection: ChapterWatermarkSpec | ChapterWatermarkCollection
                               ) -> tuple[PreparedWatermark, ...]:
    """Validate all selected chapters and emit trusted package metadata before any output."""
    if isinstance(selection, ChapterWatermarkSpec):
        return ((selection, WATERMARK_PATH, "chapter_watermark", "", prepare_chapter_watermark(book, selection)),)
    if not isinstance(selection, ChapterWatermarkCollection):
        raise ValueError("Expected a chapter watermark or bounded collection.")
    remaining = _MAX_COLLECTION_PIXELS
    output = []
    for number, spec in enumerate(_collection_specs(selection), 1):
        if remaining <= 0:
            raise ValueError("Watermark collection exceeds its decoded pixel budget.")
        credit, pixels = _prepare_watermark(book, spec, remaining)
        remaining -= pixels
        output.append((spec, _watermark_path(number), f"chapter_watermark_{number:03d}",
                       _watermark_class(number), credit))
    return tuple(output)


def _watermark_path(number: int) -> str:
    return f"images/chapter-watermark-{number:03d}.png"


def _watermark_class(number: int) -> str:
    return f"{WATERMARK_CLASS}-{number:03d}"


def watermark_styles(prepared: tuple[PreparedWatermark, ...]) -> str:
    """Use only fixed package paths and trusted ordinals; no author-supplied CSS."""
    count = len(prepared)
    if count == 0:
        return ""
    if count == 1:
        return WATERMARK_CSS
    if not 2 <= count <= 4:
        raise ValueError("Unexpected prepared watermark collection size.")
    css = WATERMARK_CSS.replace(f'  background-image: url("../{WATERMARK_PATH}");\n', "")
    return css + "".join(
        f'.{WATERMARK_CLASS}.{_watermark_class(i)}::before {{ background-image: url("../{_watermark_path(i)}"); }}\n'
        for i in range(1, count + 1)
    )
