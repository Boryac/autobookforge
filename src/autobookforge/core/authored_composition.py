"""A small, strictly explicit whole-book composition of existing authored structures."""
from collections import defaultdict, deque
from dataclasses import dataclass
import json
from pathlib import Path
import re

from .authored_chat import (
    AuthoredChat, CHAT_CSS, CHAT_MANIFEST_BYTES, authored_chat_rows,
    parse_authored_chat, prepare_authored_chat,
)
from .authored_epigraph import (
    AuthoredEpigraph, EPIGRAPH_CSS, EPIGRAPH_MANIFEST_BYTES, expected_epigraph_rows,
    parse_authored_epigraph, prepare_epigraph,
)
from .authored_interview import (
    AuthoredInterview, INTERVIEW_CSS, MAX_INTERVIEW_BYTES, expected_interview_rows,
    parse_authored_interview, prepare_authored_interview,
)
from .authored_letter import (
    AuthoredLetter, LETTER_CSS, LETTER_MANIFEST_BYTES, authored_letter_rows,
    parse_authored_letter, prepare_authored_letter,
)
from .authored_procedure import (
    AuthoredProcedure, PROCEDURE_CSS, AUTHORED_PROCEDURE_MANIFEST_BYTES,
    expected_authored_procedure_rows, parse_authored_procedure, prepare_authored_procedure,
)
from .authored_self_check import (
    AuthoredSelfCheck, SELF_CHECK_CSS, SELF_CHECK_MANIFEST_BYTES, authored_self_check_rows,
    parse_authored_self_check, prepare_authored_self_check,
)
from .authored_sidenote import (
    AuthoredSidenote, SIDENOTE_CSS, SIDENOTE_MANIFEST_BYTES, authored_sidenote_rows,
    parse_authored_sidenote, prepare_authored_sidenote,
)
from .authored_system_panel import (
    AuthoredSystemPanel, SYSTEM_PANEL_CSS, SYSTEM_PANEL_MANIFEST_BYTES, expected_system_panel_rows,
    parse_authored_system_panel, prepare_authored_system_panel,
)
from .authored_timeline import (
    AuthoredTimeline, TIMELINE_CSS, TIMELINE_MANIFEST_BYTES, authored_timeline_rows,
    parse_authored_timeline, prepare_authored_timeline,
)
from .authored_verse import AuthoredVerse, VERSE_CSS, expected_verse_rows, prepare_verse
from .verse_manifest import AUTHORED_VERSE_MAX_BYTES, parse_authored_verse
from .chapter_figure import _read_local_file
from .reference_table import (
    ReferenceTable, TABLE_CSS, REFERENCE_TABLE_MANIFEST_BYTES,
    expected_reference_table_rows, parse_reference_table, prepare_reference_table,
)
from .splitter import BookSplit

AUTHORED_COMPOSITION_V1 = "autobookforge.authored-composition.v1"
AUTHORED_COMPOSITION_V2 = "autobookforge.authored-composition.v2"
_SCHEMAS = (AUTHORED_COMPOSITION_V1, AUTHORED_COMPOSITION_V2)
_SAME_CHAPTER_PAIRS = (
    frozenset((AuthoredEpigraph, AuthoredVerse)),
    frozenset((AuthoredChat, AuthoredSidenote)),
    frozenset((AuthoredProcedure, ReferenceTable)),
    frozenset((AuthoredInterview, AuthoredSidenote)),
)
MAX_AUTHORED_PLACEMENTS = 12
MAX_COMPOSITION_CHILD_BYTES = 192 * 1024
_CHILD_PARSERS = {
    "chat": (parse_authored_chat, CHAT_MANIFEST_BYTES),
    "epigraph": (parse_authored_epigraph, EPIGRAPH_MANIFEST_BYTES),
    "interview": (parse_authored_interview, MAX_INTERVIEW_BYTES),
    "letter": (parse_authored_letter, LETTER_MANIFEST_BYTES),
    "procedure": (parse_authored_procedure, AUTHORED_PROCEDURE_MANIFEST_BYTES),
    "reference-table": (parse_reference_table, REFERENCE_TABLE_MANIFEST_BYTES),
    "self-check": (parse_authored_self_check, SELF_CHECK_MANIFEST_BYTES),
    "sidenote": (parse_authored_sidenote, SIDENOTE_MANIFEST_BYTES),
    "system-panel": (parse_authored_system_panel, SYSTEM_PANEL_MANIFEST_BYTES),
    "timeline": (parse_authored_timeline, TIMELINE_MANIFEST_BYTES),
    "verse": (parse_authored_verse, AUTHORED_VERSE_MAX_BYTES),
}
_PREPARERS = {
    AuthoredChat: (prepare_authored_chat, authored_chat_rows, CHAT_CSS),
    AuthoredEpigraph: (prepare_epigraph, expected_epigraph_rows, EPIGRAPH_CSS),
    AuthoredInterview: (prepare_authored_interview, expected_interview_rows, INTERVIEW_CSS),
    AuthoredLetter: (prepare_authored_letter, authored_letter_rows, LETTER_CSS),
    AuthoredProcedure: (prepare_authored_procedure, expected_authored_procedure_rows, PROCEDURE_CSS),
    ReferenceTable: (prepare_reference_table, expected_reference_table_rows, TABLE_CSS),
    AuthoredSelfCheck: (prepare_authored_self_check, authored_self_check_rows, SELF_CHECK_CSS),
    AuthoredSidenote: (prepare_authored_sidenote, authored_sidenote_rows, SIDENOTE_CSS),
    AuthoredSystemPanel: (prepare_authored_system_panel, expected_system_panel_rows, SYSTEM_PANEL_CSS),
    AuthoredTimeline: (prepare_authored_timeline, authored_timeline_rows, TIMELINE_CSS),
    AuthoredVerse: (prepare_verse, expected_verse_rows, VERSE_CSS),
}
_LOCAL_SELECTION = re.compile(r"[A-Za-z0-9][A-Za-z0-9_-]{0,79}\.json")
_DEVICES = {"con", "prn", "aux", "nul", *(f"{prefix}{i}" for prefix in ("com", "lpt") for i in range(10))}


@dataclass(frozen=True)
class CompositionPlacement:
    chapter_title: str
    selection: (AuthoredChat | AuthoredEpigraph | AuthoredInterview | AuthoredLetter
                | AuthoredProcedure | AuthoredSelfCheck | AuthoredSidenote | AuthoredSystemPanel
                | AuthoredTimeline | AuthoredVerse | ReferenceTable)


@dataclass(frozen=True)
class AuthoredComposition:
    placements: tuple[CompositionPlacement, ...]
    schema: str = AUTHORED_COMPOSITION_V1


def _valid_title(value: object) -> bool:
    return (isinstance(value, str) and 0 < len(value) <= 90 and value == value.strip()
            and len(value.splitlines()) == 1 and all(
                " " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000" for c in value))


def _placements(plan: AuthoredComposition) -> tuple[CompositionPlacement, ...]:
    if (type(plan) is not AuthoredComposition or not isinstance(plan.placements, tuple)
            or not 2 <= len(plan.placements) <= MAX_AUTHORED_PLACEMENTS or plan.schema not in _SCHEMAS):
        raise ValueError("Composition requires two to twelve typed chapter placements.")
    chapters: dict[int, list[CompositionPlacement]] = defaultdict(list)
    for row in plan.placements:
        if (type(row) is not CompositionPlacement or not _valid_title(row.chapter_title)
                or type(row.selection) not in _PREPARERS):
            raise ValueError("Composition requires a supported selection and exact final chapter title.")
        index = row.selection.chapter_index
        if type(index) is not int or index < 0:
            raise ValueError("Composition placements require valid final chapter indices.")
        group = chapters[index]
        if group:
            if plan.schema == AUTHORED_COMPOSITION_V1:
                raise ValueError("Composition v1 placements require distinct final chapter indices.")
            if (len(group) != 1 or row.chapter_title != group[0].chapter_title
                    or frozenset((type(row.selection), type(group[0].selection))) not in _SAME_CHAPTER_PAIRS):
                raise ValueError("Composition v2 requires one approved pair with the same exact chapter title.")
        group.append(row)
    if len({type(row.selection) for row in plan.placements}) < 2:
        raise ValueError("Composition requires at least two distinct supported structures.")
    return tuple(sorted(plan.placements, key=lambda row: row.selection.chapter_index))


def load_authored_composition(path: str | Path) -> AuthoredComposition:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Composition requires a local JSON manifest.")

    def unique(pairs):
        value = dict(pairs)
        if len(value) != len(pairs):
            raise ValueError("Duplicate composition manifest field.")
        return value

    try:
        payload = json.loads(_read_local_file(path, 12 * 1024).decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 composition manifest.") from exc
    if (type(payload) is not dict or payload.keys() != {"schema", "placements"} or payload["schema"] not in _SCHEMAS
            or type(payload["placements"]) is not list or not 2 <= len(payload["placements"]) <= MAX_AUTHORED_PLACEMENTS):
        raise ValueError("Expected the v1 or v2 composition schema and two to twelve placements.")
    placements = []
    used = {path.name.casefold()}
    remaining = MAX_COMPOSITION_CHILD_BYTES
    for row in payload["placements"]:
        if type(row) is not dict or row.keys() != {"kind", "chapter_title", "selection"}:
            raise ValueError("Expected kind, chapter_title, and selection only in each placement.")
        kind, name, title = row["kind"], row["selection"], row["chapter_title"]
        if (not isinstance(kind, str) or kind not in _CHILD_PARSERS or not _valid_title(title)
                or not isinstance(name, str) or not _LOCAL_SELECTION.fullmatch(name)
                or name.casefold() in used or name[:-5].casefold() in _DEVICES):
            raise ValueError("Use supported kinds and distinct adjacent local selection JSON files.")
        used.add(name.casefold())
        parse, limit = _CHILD_PARSERS[kind]
        try:
            raw = _read_local_file(path.parent / name, min(limit, remaining))
        except ValueError as exc:
            raise ValueError("Composition child exceeds its byte budget or is not a stable ordinary file.") from exc
        remaining -= len(raw)
        placements.append(CompositionPlacement(title, parse(raw)))
    plan = AuthoredComposition(tuple(placements), payload["schema"])
    return AuthoredComposition(_placements(plan), plan.schema)


def validate_composition_source(source: str, plan: AuthoredComposition) -> None:
    """Check exact authored rows in raw source, not only after text processing."""
    by_end = defaultdict(list)
    longest = 0
    longest_row = 0
    matched: dict[int, tuple[int, int]] = {}
    placements = _placements(plan)
    for number, row in enumerate(placements):
        _, selected_rows, _ = _PREPARERS[type(row.selection)]
        sequence = selected_rows(row.selection)
        by_end[sequence[-1]].append((number, sequence))
        longest = max(longest, len(sequence))
        longest_row = max(longest_row, max(map(len, sequence)))

    window: deque[str | None] = deque(maxlen=longest)
    nonblank_index = -1
    for match in re.finditer(r"[^\r\n]+", source):
        lo, hi = match.span()
        while lo < hi and source[lo].isspace():
            lo += 1
        if lo == hi:
            continue
        while source[hi - 1].isspace():
            hi -= 1
        # A nonblank overlong row breaks continuity without allocating a copy.
        text = source[lo:hi] if hi - lo <= longest_row else None
        window.append(text)
        nonblank_index += 1
        for number, expected in by_end.get(text, ()):
            if len(window) >= len(expected) and all(
                a == b for a, b in zip(reversed(expected), reversed(window))
            ):
                if number in matched:
                    raise ValueError("Composition requires one unambiguous authored source sequence per placement.")
                matched[number] = (nonblank_index - len(expected) + 1, nonblank_index)
    if len(matched) != len(placements):
        raise ValueError("Composition could not find an exact authored source sequence for every placement.")
    if plan.schema == AUTHORED_COMPOSITION_V2:
        spans = sorted(matched.values())
        if any(next_start <= end for (_, end), (next_start, _) in zip(spans, spans[1:])):
            raise ValueError("Composition placements cannot consume the same manuscript row.")


def prepare_authored_composition(book: BookSplit, plan: AuthoredComposition) -> tuple[dict[int, dict[int, str]], str]:
    blocks: dict[int, dict[int, str]] = {}
    styles: dict[str, None] = {}
    for row in _placements(plan):
        index = row.selection.chapter_index
        titles = [chapter.title for chapter in book.chapters if chapter.index == index]
        if titles != [row.chapter_title]:
            raise ValueError(f"Composition chapter title or index no longer matches at index {index}.")
        prepare, _, css = _PREPARERS[type(row.selection)]
        addition = prepare(book, row.selection)
        chapter_blocks = blocks.setdefault(index, {})
        if chapter_blocks.keys() & addition.keys():
            raise ValueError("Composition placements cannot consume the same manuscript row.")
        chapter_blocks.update(addition)
        styles[css] = None
    return blocks, "".join(styles)
