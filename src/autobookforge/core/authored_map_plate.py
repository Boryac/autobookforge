"""One authored map and its exact ordered legend, without EPUB registration."""

from dataclasses import dataclass
from html import escape
import json
from pathlib import Path
import re
from unicodedata import category

from .chapter_figure import InlineFigureSpec, _read_local_file, _text, prepare_figures
from .literal_fences import CODE_FENCE_RE, closed_code_fences
from .splitter import BookSplit

MAP_PLATE_SCHEMA = "autobookforge.author-map-plate.v1"
MAP_PLATE_MAX_BYTES = 16 * 1024


@dataclass(frozen=True)
class AuthoredMapPlate:
    chapter_index: int
    png_sha256: str
    alt: str
    caption: str
    after_paragraph: str
    legend_title: str
    legend_rows: tuple[str, ...]


@dataclass(frozen=True)
class PreparedMapPlate:
    figure: tuple[InlineFigureSpec, str, str, tuple[int | None, str]]
    legend_rows: tuple[int, ...]
    markup: str


def _row(value: object) -> bool:
    return (isinstance(value, str) and 0 < len(value) <= 512 and value == value.strip()
            and len(value.splitlines()) == 1 and all(not category(c).startswith("C") for c in value))


def _source_rows(selection: AuthoredMapPlate) -> tuple[str, ...]:
    if (type(selection) is not AuthoredMapPlate or type(selection.chapter_index) is not int
            or selection.chapter_index < 0 or not isinstance(selection.png_sha256, str)
            or not re.fullmatch(r"[0-9a-f]{64}", selection.png_sha256)
            or type(selection.legend_rows) is not tuple or not 2 <= len(selection.legend_rows) <= 8):
        raise ValueError("Map plate requires a chapter index, exact PNG pin and two to eight legend rows.")
    _text(selection.alt, "map alt text")
    _text(selection.caption, "map caption")
    rows = (selection.after_paragraph, selection.legend_title, *selection.legend_rows)
    if not all(map(_row, rows)) or len(set(rows)) != len(rows):
        raise ValueError("Map anchor, legend title and legend rows must be distinct exact single lines.")
    return rows


def parse_map_plate(raw: bytes) -> AuthoredMapPlate:
    if type(raw) is not bytes or not 0 < len(raw) <= MAP_PLATE_MAX_BYTES:
        raise ValueError("Map plate requires a bounded UTF-8 declaration.")

    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate map plate declaration field.")
            fields[key] = value
        return fields

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 map plate declaration.") from exc
    keys = {"schema", "chapter_index", "png_sha256", "alt", "caption", "after_paragraph",
            "legend_title", "legend_rows"}
    if (type(data) is not dict or data.keys() != keys or data["schema"] != MAP_PLATE_SCHEMA
            or type(data["legend_rows"]) is not list or not 2 <= len(data["legend_rows"]) <= 8):
        raise ValueError("Invalid map plate declaration shape.")
    del data["schema"]
    data["legend_rows"] = tuple(data["legend_rows"])
    selection = AuthoredMapPlate(**data)
    _source_rows(selection)
    return selection


def load_map_plate(path: str | Path) -> AuthoredMapPlate:
    file = Path(path)
    if file.suffix.lower() != ".json" or file.as_posix().startswith("//"):
        raise ValueError("Map plate requires a local JSON declaration.")
    return parse_map_plate(_read_local_file(file, MAP_PLATE_MAX_BYTES))


def locate_map_plate_rows(text: str, selection: AuthoredMapPlate) -> tuple[int, ...]:
    """Pin the unique physical source lines; normalize line separators only."""
    expected = _source_rows(selection)
    lines = text.replace("\r\n", "\n").replace("\r", "\n").split("\n")
    matches = [i for i, row in enumerate(lines) if row == expected[0]]
    if len(matches) != 1:
        raise ValueError("Map plate requires one unique exact source anchor.")
    start = matches[0]
    end = start + len(expected)
    if tuple(lines[start:end]) != expected:
        raise ValueError("Map legend must immediately follow its anchor in exact original order.")
    fences = closed_code_fences(lines)
    if any(i < end and j >= start for i, j in fences.items()):
        raise ValueError("Map plate source cannot be inside a fenced literal block.")
    # An unmatched opening is ambiguous: never reinterpret its following literal lines.
    # Fence-looking rows inside a known complete fence aren't independent openers.
    for i, j in fences.items():
        if j < start:
            lines[i:j + 1] = [""] * (j - i + 1)
    if any(CODE_FENCE_RE.match(line) for line in lines[:end]):
        raise ValueError("Map plate source has ambiguous literal fence context.")
    return tuple(range(start, end))


def prepare_map_plate(book: BookSplit, figure: InlineFigureSpec, selection: AuthoredMapPlate) -> PreparedMapPlate:
    """Return an unmodified native figure plus an explicitly authorized legend projection."""
    rows = _source_rows(selection)
    if (type(figure) is not InlineFigureSpec or figure.chapter_title is not None
            or (figure.chapter_index, figure.sha256, figure.alt, figure.caption, figure.after_paragraph)
            != (selection.chapter_index, selection.png_sha256, selection.alt, selection.caption,
                selection.after_paragraph)):
        raise ValueError("Map plate requires the exact authored inline figure declaration.")
    prepared = prepare_figures(book, figure)[0]
    chapter = next(ch for ch in book.chapters if ch.index == selection.chapter_index)
    span = locate_map_plate_rows(chapter.content, selection)
    anchor, native = prepared[3]
    if anchor != span[0]:
        raise ValueError("Map plate native and literal anchors must agree.")
    heading_id = "abf-map-legend-%04d" % selection.chapter_index
    items = "".join(f"<li>{escape(item)}</li>" for item in rows[2:])
    fragment = (
        f'<div class="abf-map-plate">{native}'
        f'<section class="abf-map-legend" aria-labelledby="{heading_id}">'
        f'<h2 id="{heading_id}">{escape(selection.legend_title)}</h2><ol>{items}</ol></section></div>'
    )
    return PreparedMapPlate(prepared, span[1:], fragment)
