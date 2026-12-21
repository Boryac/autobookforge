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
_PNG_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,79}\.png", re.IGNORECASE | re.ASCII)


@dataclass(frozen=True)
class InlineFigureSpec:
    """The caller supplies exact selected image bytes, digest, and authored text.

    The digest pins those bytes; it does not verify copyright or permission.
    """

    chapter_index: int
    after_paragraph: str
    png: bytes
    sha256: str
    alt: str
    caption: str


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
        data = stream.read(limit + 1)
    if len(data) > limit:
        raise ValueError("Inline figure input is too large.")
    return data


def load_inline_figure(path: str | os.PathLike[str]) -> InlineFigureSpec:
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
    if (
        not isinstance(fields, dict)
        or fields.keys() != {"chapter_index", "after_paragraph", "png", "sha256", "alt", "caption"}
        or type(fields["chapter_index"]) is not int or fields["chapter_index"] < 0
        or not all(isinstance(fields[key], str) for key in ("after_paragraph", "png", "sha256", "alt", "caption"))
        or not fields["after_paragraph"] or fields["after_paragraph"] != fields["after_paragraph"].strip()
        or any(c in fields["after_paragraph"] for c in ("\r", "\n"))
        or not _PNG_NAME.fullmatch(fields["png"])
        or not re.fullmatch(r"[0-9a-f]{64}", fields["sha256"])
    ):
        raise ValueError("Inline figure manifest requires exact fields, an adjacent PNG filename, and a lowercase SHA-256.")
    _text(fields["alt"], "alt text")
    _text(fields["caption"], "caption")
    fields["png"] = _read_local_file(manifest.parent / fields["png"], _MAX_PNG_BYTES)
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


def _prepare_figure(book: BookSplit, spec: InlineFigureSpec) -> tuple[int, str]:
    chapters = [chapter for chapter in book.chapters if chapter.index == spec.chapter_index]
    if len(chapters) != 1:
        raise ValueError("Inline figure requires one exact chapter index.")
    rows = [i for i, line in enumerate(chapters[0].content.split("\n"))
            if line.strip() and line.strip() == spec.after_paragraph]
    if len(rows) != 1:
        raise ValueError("Inline figure requires one exact, unique rendered paragraph in its selected chapter.")
    alt = _text(spec.alt, "alt text")
    caption = _text(spec.caption, "caption")

    data = spec.png
    _check_pin(data, spec.sha256)
    try:
        with Image.open(BytesIO(data), formats=("PNG",)) as image:
            width, height = image.size
            if (
                max(width, height) > 8192 or width * height > 16_000_000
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
        f'<figure class="abf-chapter-figure"><img src="{_FIGURE_PATH}" alt="{alt}" width="{fallback_width}" />'
        f'<figcaption>{caption}</figcaption></figure>'
    )
    return rows[0], markup
