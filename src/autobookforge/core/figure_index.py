"""Plan an explicit native illustration index without mutating EPUB chapter markup."""

from dataclasses import dataclass
from html import escape
import json
from pathlib import Path
import re

from .chapter_figure import InlineFigureCollection, InlineFigureSpec, _read_local_file, _text, prepare_figures
from .splitter import BookSplit

FIGURE_INDEX_SCHEMA = "autobookforge.author-figure-index.v1"
FIGURE_INDEX_PATH = "abf-illustration-index.xhtml"
FIGURE_INDEX_TITLE = "插图目录"
FIGURE_INDEX_RETURN_LABEL = "返回插图目录"
FIGURE_INDEX_MAX_BYTES = 32 * 1024
_DIGEST = re.compile(r"[0-9a-f]{64}", re.ASCII)
_EPUB_NS = "http://www.idpf.org/2007/ops"
FIGURE_INDEX_CSS = """
.abf-loi { max-width: 38em; margin: 1.5em auto; padding-inline: .75em; text-align: start; }
.abf-loi h1 { text-indent: 0; }
.abf-loi li + li { margin-block-start: .75em; }
.abf-loi li p { margin: 0; text-indent: 0; font-weight: bold; }
.abf-loi a, .abf-figure-index-return { overflow-wrap: anywhere; }
.abf-figure-index-return { display: inline-block; margin: .2em .75em 1em; font-size: .88em; }
"""


@dataclass(frozen=True)
class FigureIndexEntry:
    chapter_index: int
    png_sha256: str
    alt: str
    caption: str


@dataclass(frozen=True)
class FigureIndexSelection:
    entries: tuple[FigureIndexEntry, ...]


@dataclass(frozen=True)
class FigureIndexLink:
    chapter_index: int
    figure_id: str
    entry_id: str

    @property
    def return_markup(self) -> str:
        href = f"{FIGURE_INDEX_PATH}#{self.entry_id}"
        return f'<a class="abf-figure-index-return" href="{href}">{FIGURE_INDEX_RETURN_LABEL}</a>'


@dataclass(frozen=True)
class PreparedFigureIndex:
    figures: tuple[tuple[InlineFigureSpec, str, str, tuple[int | None, str]], ...]
    links: tuple[FigureIndexLink, ...]
    markup: str
    path: str = FIGURE_INDEX_PATH


def _validate(selection: FigureIndexSelection) -> None:
    if (type(selection) is not FigureIndexSelection or type(selection.entries) is not tuple
            or not 1 <= len(selection.entries) <= 8):
        raise ValueError("Figure index needs one to eight literal author selections.")
    chapters, pins = set(), set()
    for entry in selection.entries:
        if (type(entry) is not FigureIndexEntry or type(entry.chapter_index) is not int
                or entry.chapter_index < 0 or not isinstance(entry.png_sha256, str)
                or not _DIGEST.fullmatch(entry.png_sha256)):
            raise ValueError("Figure index field requires an exact chapter index and lowercase PNG SHA-256.")
        _text(entry.alt, "alt text")
        _text(entry.caption, "caption")
        if entry.chapter_index in chapters or entry.png_sha256 in pins:
            raise ValueError("Figure index entries must use distinct chapter IDs and PNG pins.")
        chapters.add(entry.chapter_index)
        pins.add(entry.png_sha256)


def parse_figure_index(raw: bytes) -> FigureIndexSelection:
    if type(raw) is not bytes or not 0 < len(raw) <= FIGURE_INDEX_MAX_BYTES:
        raise ValueError("Figure index exceeds the bounded declaration size.")

    def unique(pairs):
        fields = {}
        for name, value in pairs:
            if name in fields:
                raise ValueError("Duplicate figure index JSON field.")
            fields[name] = value
        return fields

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Figure index must be exact UTF-8 JSON.") from exc
    if (not isinstance(data, dict) or data.keys() != {"schema", "entries"}
            or data["schema"] != FIGURE_INDEX_SCHEMA or not isinstance(data["entries"], list)
            or not 1 <= len(data["entries"]) <= 8
            or any(not isinstance(row, dict) or row.keys() != {"chapter_index", "png_sha256", "alt", "caption"}
                   for row in data["entries"])):
        raise ValueError("Figure index requires its exact schema and bounded literal author entries.")
    selected = FigureIndexSelection(tuple(FigureIndexEntry(**row) for row in data["entries"]))
    _validate(selected)
    return selected


def load_figure_index(path: str | Path) -> FigureIndexSelection:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Figure index requires one local JSON declaration.")
    return parse_figure_index(_read_local_file(path, FIGURE_INDEX_MAX_BYTES))


def link_indexed_native_figure(markup: str, link: FigureIndexLink) -> str:
    """Attach navigation only to the known, already validated native figure."""
    opener = '<figure class="abf-chapter-figure">'
    if not markup.startswith(opener) or not markup.endswith("</figure>"):
        raise ValueError("Figure index target must be an exact native chapter figure.")
    return f'{opener[:-1]} id="{link.figure_id}">{markup[len(opener):]}' + link.return_markup


def prepare_figure_index(book: BookSplit, figures: InlineFigureSpec | InlineFigureCollection,
                         selection: FigureIndexSelection) -> PreparedFigureIndex:
    """Plan the backmatter XHTML and paired link IDs from unmodified native figures.

    The caller must attach each planned ID to exactly its figure and place the
    reciprocal link next to it. No image, chapter markup or book is changed here.
    """
    _validate(selection)
    prepared = prepare_figures(book, figures)
    specs = {spec.chapter_index: spec for spec, _, _, _ in prepared}
    selected = {entry.chapter_index: entry for entry in selection.entries}
    for entry in selection.entries:
        spec = specs.get(entry.chapter_index)
        if spec is None or (spec.sha256, spec.alt, spec.caption) != (entry.png_sha256, entry.alt, entry.caption):
            raise ValueError("Figure index entry does not match an exact selected figure.")
    ordered = [chapter for chapter in book.chapters if chapter.index in selected]
    if [chapter.index for chapter in ordered] != [entry.chapter_index for entry in selection.entries]:
        raise ValueError("Figure index entries must follow the source chapter order.")

    links, items = [], []
    title_id = "abf-loi-title"
    for chapter, entry in zip(ordered, selection.entries, strict=True):
        index = chapter.index
        link = FigureIndexLink(index, f"abf-figure-ch-{index:04d}", f"abf-loi-ch-{index:04d}")
        links.append(link)
        chapter_title = _text(chapter.title, "chapter title")
        href = f"chap_{index:04d}.xhtml#{link.figure_id}"
        items.append(f'<li id="{link.entry_id}"><p>{chapter_title}</p>'
                     f'<a href="{href}">{escape(entry.caption, quote=True)}</a></li>')
    markup = (f'<nav xmlns:epub="{_EPUB_NS}" epub:type="loi" aria-labelledby="{title_id}" class="abf-loi">'
              f'<h1 id="{title_id}">{FIGURE_INDEX_TITLE}</h1><ol>{"".join(items)}</ol></nav>')
    return PreparedFigureIndex(prepared, tuple(links), markup)
