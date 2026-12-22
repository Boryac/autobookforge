"""One explicit system panel from existing authored rows, never inferred."""
from collections import deque
from dataclasses import dataclass
from html import escape
import json
from pathlib import Path
import re

from .chapter_figure import _read_local_file
from .splitter import BookSplit

SYSTEM_PANEL_MANIFEST_BYTES = 12 * 1024
SYSTEM_PANEL_CSS = """
.abf-system-panel { box-sizing: border-box; max-width: 34em; min-width: 0; margin: 1.35em auto;
  padding: .75em .85em; border: thin solid currentColor; overflow-wrap: anywhere; }
.abf-system-panel > h2 { margin: 0 0 .58em; padding-block-end: .42em; border-block-end: thin solid currentColor;
  font-size: 1.08em; line-height: 1.45; text-align: left; text-align: start; text-indent: 0; }
.abf-system-panel .abf-system-panel-rows > p { margin: .32em 0; text-align: left; text-align: start; text-indent: 0; }
@media screen and (min-width: 42em) { .abf-system-panel { padding-inline: 1.22em; } }
"""
_PHYSICAL_LINES = re.compile(r"([^\r\n]*)(?:\r\n|\r|\n|$)")


@dataclass(frozen=True)
class AuthoredSystemPanel:
    chapter_index: int
    chapter_title: str
    title: str
    rows: tuple[str, ...]


def _line(value: object, limit: int) -> bool:
    return (isinstance(value, str) and 0 < len(value) <= limit and value == value.strip()
            and len(value.splitlines()) == 1 and all(
                " " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000" for c in value))


def expected_system_panel_rows(spec: AuthoredSystemPanel) -> tuple[str, ...]:
    if (type(spec) is not AuthoredSystemPanel or type(spec.chapter_index) is not int or spec.chapter_index < 0
            or not _line(spec.chapter_title, 90) or not _line(spec.title, 100) or not isinstance(spec.rows, tuple)
            or not 1 <= len(spec.rows) <= 8 or not all(_line(row, 320) for row in spec.rows)):
        raise ValueError("System panel requires the exact chapter, a visible title and one to eight authored rows.")
    return (spec.title, *spec.rows)


def parse_authored_system_panel(raw: bytes) -> AuthoredSystemPanel:
    if not isinstance(raw, bytes) or not 0 < len(raw) <= SYSTEM_PANEL_MANIFEST_BYTES:
        raise ValueError("System panel declaration exceeds its local bounds.")

    def unique(pairs):
        payload = dict(pairs)
        if len(payload) != len(pairs):
            raise ValueError("Duplicate system panel declaration field.")
        return payload

    try:
        payload = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 system panel declaration.") from exc
    if (not isinstance(payload, dict) or payload.keys() != {"chapter_index", "chapter_title", "title", "rows"}
            or not isinstance(payload["rows"], list)):
        raise ValueError("Expected chapter_index, chapter_title, title and rows only.")
    payload["rows"] = tuple(payload["rows"])
    spec = AuthoredSystemPanel(**payload)
    expected_system_panel_rows(spec)
    return spec


def load_authored_system_panel(path: str | Path) -> AuthoredSystemPanel:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("System panel requires a local JSON declaration.")
    return parse_authored_system_panel(_read_local_file(path, SYSTEM_PANEL_MANIFEST_BYTES))


def locate_system_panel(source: str, spec: AuthoredSystemPanel) -> tuple[int, ...]:
    """Match one exact retained run with only a bounded window of source lines."""
    expected = expected_system_panel_rows(spec)
    cap = max(map(len, expected))
    window: deque[tuple[int, str | None]] = deque(maxlen=len(expected))
    selected = None
    for index, match in enumerate(_PHYSICAL_LINES.finditer(source)):
        lo, hi = match.span(1)
        while lo < hi and source[lo].isspace():
            lo += 1
        if lo == hi:
            continue
        while source[hi - 1].isspace():
            hi -= 1
        val = source[lo:hi] if hi - lo <= cap else None
        window.append((index, val))
        if val == expected[-1] and tuple(value for _, value in window) == expected:
            if selected is not None:
                raise ValueError("System panel must match one unique exact authored title-and-body sequence.")
            selected = tuple(i for i, _ in window)
    if selected is None:
        raise ValueError("System panel could not match the exact authored title and body rows.")
    return selected


def prepare_authored_system_panel(book: BookSplit, spec: AuthoredSystemPanel) -> dict[int, str]:
    expected_system_panel_rows(spec)
    choices = [chapter for chapter in book.chapters if chapter.index == spec.chapter_index]
    if len(choices) != 1 or choices[0].title != spec.chapter_title:
        raise ValueError("System panel does not match one exact final chapter title and index.")
    indices = locate_system_panel(choices[0].content, spec)
    live_rows = "".join(f"<p>{escape(row)}</p>" for row in spec.rows)
    markup = ('<section class="abf-system-panel" aria-labelledby="abf-system-panel-title">'
              f'<h2 id="abf-system-panel-title">{escape(spec.title)}</h2>'
              f'<div class="abf-system-panel-rows">{live_rows}</div></section>')
    return {indices[0]: markup, **dict.fromkeys(indices[1:], "")}
