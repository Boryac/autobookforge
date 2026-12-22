"""Native two-column table from an explicitly selected exact authored block."""
from dataclasses import dataclass
from html import escape
import json
import re
from pathlib import Path

from .chapter_figure import _read_local_file
from .splitter import BookSplit

REFERENCE_TABLE_MANIFEST_BYTES = 16 * 1024
TABLE_CSS = """
.abf-reference-table { width: 100%; table-layout: fixed; border-collapse: collapse; margin-block: 1.25em; }
.abf-reference-table caption { margin-block-end: .45em; text-align: start; font-weight: bold; }
.abf-reference-table th, .abf-reference-table td {
  padding: .45em .55em; border-block-end: thin solid currentColor; vertical-align: top;
  text-align: start; white-space: normal; overflow-wrap: anywhere;
}
.abf-reference-table th:first-child { width: 38%; }
"""


@dataclass(frozen=True)
class ReferenceTable:
    chapter_index: int
    caption: str
    header: tuple[str, str]
    rows: tuple[tuple[str, str], ...]


def load_reference_table(path: str | Path) -> ReferenceTable:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Reference table requires local JSON.")

    return parse_reference_table(_read_local_file(path, REFERENCE_TABLE_MANIFEST_BYTES))


def parse_reference_table(raw: bytes) -> ReferenceTable:
    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate reference table field.")
            fields[key] = value
        return fields

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 table manifest.") from exc
    if (not isinstance(data, dict) or data.keys() != {"chapter_index", "caption", "header", "rows"}
            or not isinstance(data["header"], list) or len(data["header"]) != 2
            or not isinstance(data["rows"], list) or not 1 <= len(data["rows"]) <= 8
            or any(not isinstance(row, list) or len(row) != 2 for row in data["rows"])):
        raise ValueError("Reference table needs a caption, two headers and one to eight rows.")
    return ReferenceTable(data["chapter_index"], data["caption"], tuple(data["header"]),
                          tuple(tuple(row) for row in data["rows"]))


def _cell(value: str, limit: int) -> bool:
    return (isinstance(value, str) and 0 < len(value) <= limit and value == value.strip()
            and "|" not in value and len(value.splitlines()) == 1
            and all(" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000" for c in value))


_LONG_ASCII_RUN = re.compile(r"[A-Za-z0-9]{10,}")


def _render_cell(value: str) -> str:
    """Native break opportunities without changing the displayed/copyable string."""
    chunks = []
    previous = 0
    for match in _LONG_ASCII_RUN.finditer(value):
        chunks.append(escape(value[previous:match.start()]))
        run = match.group()
        chunks.append("<wbr />".join(run[i:i + 6] for i in range(0, len(run), 6)))
        previous = match.end()
    chunks.append(escape(value[previous:]))
    return "".join(chunks)


def expected_reference_table_rows(spec: ReferenceTable) -> tuple[str, ...]:
    if type(spec.chapter_index) is not int or spec.chapter_index < 0:
        raise ValueError("Reference table requires a non-negative exact chapter index.")
    if (not isinstance(spec.header, tuple) or len(spec.header) != 2 or not isinstance(spec.rows, tuple)
            or not 1 <= len(spec.rows) <= 8 or any(not isinstance(row, tuple) or len(row) != 2 for row in spec.rows)
            or not _cell(spec.caption, 120) or any(not _cell(i, 64) for i in spec.header)
            or any(not _cell(cell, 160) for row in spec.rows for cell in row)):
        raise ValueError("Reference table text and dimensions exceed the supported bounds.")
    expected = [spec.caption, *(" | ".join(row) for row in (spec.header, *spec.rows))]
    return tuple(expected)


def prepare_reference_table(book: BookSplit, spec: ReferenceTable) -> dict[int, str]:
    expected = expected_reference_table_rows(spec)
    chapters = [chapter for chapter in book.chapters if chapter.index == spec.chapter_index]
    if len(chapters) != 1:
        raise ValueError("Reference table requires one exact chapter.")
    rendered = [(i, line.strip()) for i, line in enumerate(chapters[0].content.split("\n")) if line.strip()]
    candidates = [i for i in range(len(rendered) - len(expected) + 1)
                  if tuple(s for _, s in rendered[i:i+len(expected)]) == expected]
    if len(candidates) != 1:
        raise ValueError("Reference table must match one exact contiguous authored block.")
    rows = rendered[candidates[0]:candidates[0]+len(expected)]
    cells = "".join(f'<tr><th scope="row">{_render_cell(a)}</th><td>{_render_cell(b)}</td></tr>' for a,b in spec.rows)
    columns = "".join(f'<th scope="col">{_render_cell(h)}</th>' for h in spec.header)
    markup = (f'<table class="abf-reference-table"><caption>{_render_cell(spec.caption)}</caption>'
              f'<thead><tr>{columns}</tr></thead><tbody>{cells}</tbody></table>')
    result = dict.fromkeys((i for i,_ in rows), "")
    result[rows[0][0]] = markup
    return result
