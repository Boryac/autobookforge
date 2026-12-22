"""One explicit epistolary inset, matched to existing adjacent manuscript rows."""
from dataclasses import dataclass
from html import escape
import json
from pathlib import Path

from .chapter_figure import _read_local_file
from .splitter import BookSplit

LETTER_CSS = """
.abf-letter { max-inline-size: 36em; margin: 1.5em auto; padding: .8em .8em .65em; border-block: thin solid currentColor; overflow-wrap: anywhere; }
.abf-letter p { text-indent: 0; }
.abf-letter .abf-letter-date, .abf-letter .abf-letter-signoff { text-align: end; }
.abf-letter .abf-letter-salutation { margin-block: .65em .8em; }
.abf-letter .abf-letter-body { margin-block: .65em; }
@media (min-width: 44em) { .abf-letter { padding-inline: 1.65em; } }
"""


@dataclass(frozen=True)
class AuthoredLetter:
    chapter_index: int
    date: str
    salutation: str
    paragraphs: tuple[str, ...]
    signoff: str


def _valid_line(value: object, limit: int) -> bool:
    return (isinstance(value, str) and 0 < len(value) <= limit and value == value.strip()
            and len(value.splitlines()) == 1
            and all(" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd"
                    or c >= "\U00010000" for c in value))


def authored_letter_rows(spec: AuthoredLetter) -> tuple[str, ...]:
    if type(spec.chapter_index) is not int or spec.chapter_index < 0:
        raise ValueError("Letter needs an exact non-negative chapter index.")
    if (not isinstance(spec.paragraphs, tuple) or not 1 <= len(spec.paragraphs) <= 4
            or not _valid_line(spec.date, 100) or not _valid_line(spec.salutation, 160)
            or not _valid_line(spec.signoff, 160)
            or not all(_valid_line(p, 850) for p in spec.paragraphs)):
        raise ValueError("Letter needs a literal date, salutation, one to four body rows, and signoff.")
    return (spec.date, spec.salutation, *spec.paragraphs, spec.signoff)


LETTER_MANIFEST_BYTES = 24 * 1024


def load_authored_letter(path: str | Path) -> AuthoredLetter:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Letter requires one local JSON declaration.")

    return parse_authored_letter(_read_local_file(path, LETTER_MANIFEST_BYTES))


def parse_authored_letter(raw: bytes) -> AuthoredLetter:
    def unique(pairs):
        fields = dict(pairs)
        if len(fields) != len(pairs):
            raise ValueError("Duplicate letter declaration field.")
        return fields

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 letter declaration.") from exc
    if (not isinstance(data, dict) or set(data) != {"chapter_index", "date", "salutation", "paragraphs", "signoff"}
            or not isinstance(data["paragraphs"], list)):
        raise ValueError("Expected chapter_index, date, salutation, paragraphs and signoff only.")
    data["paragraphs"] = tuple(data["paragraphs"])
    spec = AuthoredLetter(**data)
    authored_letter_rows(spec)
    return spec


def select_authored_letter(source: str, spec: AuthoredLetter) -> tuple[int, ...]:
    """Return exact nonblank row indices, leaving any interposed blank rows untouched."""
    rows = authored_letter_rows(spec)
    candidates = [(i, line.strip()) for i, line in enumerate(source.split("\n")) if line.strip()]
    matches = []
    for index, (_, line) in enumerate(candidates):
        if line == rows[0]:
            window = candidates[index:index + len(rows)]
            if tuple(value for _, value in window) == rows:
                matches.append(tuple(i for i, _ in window))
                if len(matches) > 1:
                    break
    if len(matches) != 1:
        raise ValueError("Choose one unambiguous contiguous authored letter.")
    return matches[0]


def prepare_authored_letter(book: BookSplit, spec: AuthoredLetter) -> dict[int, str]:
    authored_letter_rows(spec)
    chapters = [chapter for chapter in book.chapters if chapter.index == spec.chapter_index]
    if len(chapters) != 1:
        raise ValueError("Select one exact final letter chapter.")
    indices = select_authored_letter(chapters[0].content, spec)
    body = "".join(f"<p>{escape(text)}</p>" for text in spec.paragraphs)
    markup = ('<section class="abf-letter" aria-label="书信">'
              f'<p class="abf-letter-date">{escape(spec.date)}</p>'
              f'<p class="abf-letter-salutation">{escape(spec.salutation)}</p>'
              f'<div class="abf-letter-body">{body}</div>'
              f'<p class="abf-letter-signoff">{escape(spec.signoff)}</p></section>')
    return {indices[0]: markup, **dict.fromkeys(indices[1:], "")}
