"""Explicit author-selected in-text citations and native bibliography backmatter."""

from dataclasses import dataclass
from html import escape
import json
from io import StringIO
from pathlib import Path

from .chapter_figure import _read_local_file
from .splitter import BookSplit

BIBLIOGRAPHY_PATH = "abf-bibliography.xhtml"
BIBLIOGRAPHY_TITLE = "参考文献"
BIBLIOGRAPHY_MAX_BYTES = 48 * 1024
BIBLIOGRAPHY_MAX_ENTRIES = 12
BIBLIOGRAPHY_MAX_CITATIONS_PER_ENTRY = 4
BIBLIOGRAPHY_CSS = """
.abf-bibliography { max-width: 44em; margin-inline: auto; padding-inline: .8em; overflow-wrap: anywhere; }
.abf-bibliography > ul { padding-inline-start: 1.3em; }
.abf-bibliography-entry { margin-block-end: 1.2em; }
.abf-bibliography-entry > p { text-indent: 0; }
.abf-bibliography-marker { font-weight: 600; }
.abf-bibliography-ref { overflow-wrap: anywhere; }
"""
_EPUB_NS = 'xmlns:epub="http://www.idpf.org/2007/ops"'


@dataclass(frozen=True)
class BibliographyCitation:
    chapter_index: int
    paragraph: str


@dataclass(frozen=True)
class BibliographyEntry:
    marker: str
    reference: str
    citations: tuple[BibliographyCitation, ...]


@dataclass(frozen=True)
class AuthoredBibliography:
    entries: tuple[BibliographyEntry, ...]


def _text(value: str, limit: int) -> bool:
    return (isinstance(value, str) and 0 < len(value) <= limit and value == value.strip()
            and len(value.splitlines()) == 1
            and all(" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000"
                    for c in value))


def _validate(selection: AuthoredBibliography) -> None:
    if (type(selection) is not AuthoredBibliography or type(selection.entries) is not tuple
            or not 1 <= len(selection.entries) <= BIBLIOGRAPHY_MAX_ENTRIES):
        raise ValueError("Bibliography requires 1–12 explicit entries.")
    markers = set()
    references = set()
    for entry in selection.entries:
        if (type(entry) is not BibliographyEntry or not _text(entry.marker, 48) or not _text(entry.reference, 1200)
                or entry.marker in markers or entry.reference in references or type(entry.citations) is not tuple
                or not 1 <= len(entry.citations) <= BIBLIOGRAPHY_MAX_CITATIONS_PER_ENTRY):
            raise ValueError("Each bibliography entry needs a distinct marker, literal reference and 1–4 citations.")
        markers.add(entry.marker)
        references.add(entry.reference)
        citation_keys = set()
        for citation in entry.citations:
            if (type(citation) is not BibliographyCitation or type(citation.chapter_index) is not int
                    or citation.chapter_index < 0 or not _text(citation.paragraph, 1800)):
                raise ValueError("Every citation needs an exact chapter index and literal paragraph.")
            key = (citation.chapter_index, citation.paragraph)
            if key in citation_keys:
                raise ValueError("Duplicate bibliography citation for the same marker and paragraph.")
            citation_keys.add(key)


def parse_authored_bibliography(raw: bytes) -> AuthoredBibliography:
    if type(raw) is not bytes or not 0 < len(raw) <= BIBLIOGRAPHY_MAX_BYTES:
        raise ValueError("Bibliography exceeds the local declaration limit.")

    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise ValueError("Duplicate bibliography declaration field.")
            result[key] = value
        return result

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Bibliography must be exact UTF-8 JSON.") from exc
    if (not isinstance(data, dict) or data.keys() != {"schema", "entries"}
            or data["schema"] != "autobookforge.authored-bibliography.v1"
            or not isinstance(data["entries"], list)
            or not 1 <= len(data["entries"]) <= BIBLIOGRAPHY_MAX_ENTRIES):
        raise ValueError("Bibliography requires the authored-bibliography.v1 schema and explicit entries.")
    entries = []
    for entry in data["entries"]:
        if (not isinstance(entry, dict) or entry.keys() != {"marker", "reference", "citations"}
                or not isinstance(entry["citations"], list)
                or not 1 <= len(entry["citations"]) <= BIBLIOGRAPHY_MAX_CITATIONS_PER_ENTRY
                or any(not isinstance(row, dict) or row.keys() != {"chapter_index", "paragraph"}
                       for row in entry["citations"])):
            raise ValueError("Each bibliography entry needs its marker, literal reference and exact citations.")
        entries.append(BibliographyEntry(entry["marker"], entry["reference"],
                                         tuple(BibliographyCitation(**row) for row in entry["citations"])))
    selection = AuthoredBibliography(tuple(entries))
    _validate(selection)
    return selection


def load_authored_bibliography(path: str | Path) -> AuthoredBibliography:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Bibliography requires an explicit local JSON declaration.")
    return parse_authored_bibliography(_read_local_file(path, BIBLIOGRAPHY_MAX_BYTES))


def validate_bibliography_source(text: str, selection: AuthoredBibliography) -> None:
    """Require original literal rows before a text clean/correction can create a match."""
    _validate(selection)
    remaining = {cite.paragraph for entry in selection.entries for cite in entry.citations}
    for row in StringIO(text):
        remaining.discard(row.strip())
        if not remaining:
            return
    raise ValueError("Missing authored bibliography citation in the original manuscript.")


def prepare_bibliography(book: BookSplit, selection: AuthoredBibliography) -> tuple[dict[int, dict[int, str]], str]:
    _validate(selection)
    # Index bounded selected paragraphs, not every line of the book. Check each selected chapter once.
    targets = {}
    for entry in selection.entries:
        for citation in entry.citations:
            targets.setdefault(citation.chapter_index, {})[citation.paragraph] = None
    selected_chapters = set()
    for chapter in book.chapters:
        pending = targets.get(chapter.index)
        if pending is None:
            continue
        if chapter.index in selected_chapters:
            raise ValueError("Bibliography citation needs one exact chapter.")
        selected_chapters.add(chapter.index)
        for idx, row in enumerate(chapter.content.split("\n")):
            row = row.strip()
            if row in pending:
                if pending[row] is not None:
                    raise ValueError("Bibliography citation paragraph must occur exactly once.")
                pending[row] = idx
    if any(position is None for rows in targets.values() for position in rows.values()):
        raise ValueError("Missing exact authored bibliography citation paragraph.")

    replacements = {}
    entries = []
    for entry_no, entry in enumerate(selection.entries, 1):
        entry_id = f"abf-bib-entry-{entry_no}"
        backlinks = []
        for cite_no, cite in enumerate(entry.citations, 1):
            left, hit, _ = cite.paragraph.partition(entry.marker)
            if not hit or entry.marker in cite.paragraph[len(left) + 1:]:
                raise ValueError("Bibliography marker must occur exactly once in the selected paragraph.")
            cite_id = f"abf-bib-ref-{entry_no}-{cite_no}"
            row = targets[cite.chapter_index][cite.paragraph]
            anchor = (
                f'<a {_EPUB_NS} class="abf-bibliography-ref" id="{cite_id}" epub:type="biblioref"'
                f' role="doc-biblioref" href="{BIBLIOGRAPHY_PATH}#{entry_id}">{escape(hit)}</a>'
            )
            replacements.setdefault((cite.chapter_index, row, cite.paragraph), []).append(
                (len(left), len(left) + len(hit), anchor)
            )
            backlinks.append(f'<li><a href="chap_{cite.chapter_index:04d}.xhtml#{cite_id}">'
                             f'返回第 {cite.chapter_index + 1} 章引文 {cite_no}</a></li>')
        entries.append(f'<li id="{entry_id}" class="abf-bibliography-entry" epub:type="biblioentry">'
                       f'<p><span class="abf-bibliography-marker">{escape(entry.marker)}</span> '
                       f'<span class="abf-bibliography-text">{escape(entry.reference)}</span></p>'
                       f'<ul>{"".join(backlinks)}</ul></li>')
    affected = {}
    for (chapter_index, row, paragraph), spans in replacements.items():
        pieces = ["<p>"]
        cursor = 0
        for start, end, anchor in sorted(spans):
            if start < cursor:
                raise ValueError("Bibliography marker ranges overlap in the selected paragraph.")
            pieces.extend((escape(paragraph[cursor:start]), anchor))
            cursor = end
        pieces.extend((escape(paragraph[cursor:]), "</p>"))
        affected.setdefault(chapter_index, {})[row] = "".join(pieces)
    page = (f'<section {_EPUB_NS} class="abf-bibliography" epub:type="bibliography" role="doc-bibliography"'
            f' aria-labelledby="abf-bibliography-title"><h1 id="abf-bibliography-title">{BIBLIOGRAPHY_TITLE}</h1>'
            f'<ul>{"".join(entries)}</ul></section>')
    return affected, page
