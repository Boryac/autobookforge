"""An exact author-attached note, not a citation parser or source verifier."""
from dataclasses import dataclass
from html import escape

from .splitter import BookSplit


@dataclass(frozen=True)
class ScholarlyNote:
    chapter_index: int
    paragraph: str
    label: str
    note: str


def validate_bibliography_note_rows(
    bibliography_blocks: dict[int, dict[int, str]], note: ScholarlyNote, note_blocks: dict[int, str],
) -> None:
    if note_blocks.keys() & bibliography_blocks.get(note.chapter_index, {}).keys():
        raise ValueError("Bibliography and scholarly note cannot use the same manuscript row.")


def prepare_scholarly_note(book: BookSplit, spec: ScholarlyNote) -> tuple[dict[int, str], str]:
    chapters = [ch for ch in book.chapters if ch.index == spec.chapter_index]
    if type(spec.chapter_index) is not int or len(chapters) != 1:
        raise ValueError("Scholarly note requires one exact chapter index.")
    fields = (spec.paragraph, spec.label, spec.note)
    if any(not isinstance(field, str) or not field or field.strip() != field or len(field) > limit
           or any(not (" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000") for c in field)
           for field, limit in zip(fields, (4096, 40, 4096))):
        raise ValueError("Scholarly note requires nonempty single-line authored paragraph, label, and note.")
    rows = [i for i, raw in enumerate(chapters[0].content.split("\n")) if raw.strip() == spec.paragraph]
    if len(rows) != 1:
        raise ValueError("Scholarly note requires one exact, unique rendered paragraph.")
    paragraph, label, text = (escape(field) for field in fields)
    ns = 'xmlns:epub="http://www.idpf.org/2007/ops"'
    linked = (
        f'<p>{paragraph} <sup><a {ns} id="abf-note-ref-001" href="#abf-note-001" '
        f'epub:type="noteref" role="doc-noteref">{label}</a></sup></p>'
    )
    note = (
        f'<aside {ns} class="footnote" id="abf-note-001" epub:type="footnote" role="doc-footnote">'
        f'<p><strong>{label}</strong> {text}</p>'
        '<p><a class="footnote-back" href="#abf-note-ref-001">返回正文</a></p></aside>'
    )
    return {rows[0]: linked}, note
