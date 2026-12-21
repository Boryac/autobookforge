"""Explicit chronological record roles; no parsing or calendar inference."""

from dataclasses import dataclass
from html import escape

from .splitter import BookSplit


@dataclass(frozen=True)
class AnnalRecord:
    """Identify three consecutive visible paragraphs in one chapter."""

    chapter_index: int
    date: str
    record: str
    editorial_note: str


ANNALS_CSS = """
.annal-entry { margin: 1em 0; }
.annal-date { font-weight: bold; }
.annal-note { border-inline-start: 1px solid currentColor; padding-inline-start: 0.7em; }
@media (min-width: 40em) {
  .abf-annals .annal-entry {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 3fr);
    column-gap: 1em;
    align-items: start;
  }
  .abf-annals .annal-note { grid-column: 2; }
}
"""


def prepare_annal(book: BookSplit, row: AnnalRecord) -> tuple[tuple[int, int, int], str]:
    chapters = [ch for ch in book.chapters if ch.index == row.chapter_index]
    if type(row.chapter_index) is not int or len(chapters) != 1:
        raise ValueError("Annal entry requires one exact chapter index.")
    fields = (row.date, row.record, row.editorial_note)
    if any(not isinstance(field, str) or not field or field != field.strip()
           or any(not (" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000")
                  for c in field) for field in fields):
        raise ValueError("Annal entry requires three nonempty, single-line authored fields.")
    lines = [(i, line.strip()) for i, line in enumerate(chapters[0].content.split("\n")) if line.strip()]
    matches = [i for i in range(len(lines) - 2) if tuple(line for _, line in lines[i:i+3]) == fields]
    if len(matches) != 1:
        raise ValueError("Annal entry requires one exact, unique sequence of date, record, and editorial note.")
    first, second, third = (i for i, _ in lines[matches[0]:matches[0]+3])
    date, record, note = (escape(field) for field in fields)
    return ((first, second, third),
            f'<article class="annal-entry"><header class="annal-date">{date}</header>'
            f'<p class="annal-record">{record}</p><aside class="annal-note">{note}</aside></article>')
