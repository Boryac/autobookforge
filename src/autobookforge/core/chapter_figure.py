"""Prepare one caller-selected chapter illustration from already supplied PNG bytes."""

from dataclasses import dataclass
from hashlib import sha256
from html import escape
from io import BytesIO

from PIL import Image

from .splitter import BookSplit


_FIGURE_PATH = "images/figure-001.png"
_PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
_MAX_PNG_BYTES = 8 * 1024 * 1024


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
    if (
        not isinstance(data, bytes) or len(data) > _MAX_PNG_BYTES
        or not data.startswith(_PNG_SIGNATURE) or sha256(data).hexdigest() != spec.sha256
    ):
        raise ValueError("Inline figure requires pinned PNG bytes (at most 8 MiB).")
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

    markup = f'<figure><img src="{_FIGURE_PATH}" alt="{alt}" /><figcaption>{caption}</figcaption></figure>'
    return rows[0], markup
