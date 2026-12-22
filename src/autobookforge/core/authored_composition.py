"""A small, strictly explicit whole-book composition of existing authored structures."""
from dataclasses import dataclass
import json
from pathlib import Path
import re

from .authored_chat import AuthoredChat, CHAT_CSS, load_authored_chat, prepare_authored_chat
from .authored_letter import AuthoredLetter, LETTER_CSS, load_authored_letter, prepare_authored_letter
from .authored_timeline import AuthoredTimeline, TIMELINE_CSS, load_authored_timeline, prepare_authored_timeline
from .chapter_figure import _read_local_file
from .splitter import BookSplit, Chapter

_SCHEMA = "autobookforge.authored-composition.v1"
_LOADERS = {"chat": load_authored_chat, "letter": load_authored_letter, "timeline": load_authored_timeline}
_PREPARERS = {
    AuthoredChat: (prepare_authored_chat, CHAT_CSS),
    AuthoredLetter: (prepare_authored_letter, LETTER_CSS),
    AuthoredTimeline: (prepare_authored_timeline, TIMELINE_CSS),
}
_LOCAL_SELECTION = re.compile(r"[A-Za-z0-9][A-Za-z0-9_-]{0,79}\.json")
_DEVICES = {"con", "prn", "aux", "nul", *(f"{prefix}{i}" for prefix in ("com", "lpt") for i in range(10))}


@dataclass(frozen=True)
class CompositionPlacement:
    chapter_title: str
    selection: AuthoredChat | AuthoredLetter | AuthoredTimeline


@dataclass(frozen=True)
class AuthoredComposition:
    placements: tuple[CompositionPlacement, ...]


def _valid_title(value: object) -> bool:
    return (isinstance(value, str) and 0 < len(value) <= 90 and value == value.strip()
            and len(value.splitlines()) == 1 and all(
                " " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000" for c in value))


def _placements(plan: AuthoredComposition) -> tuple[CompositionPlacement, ...]:
    if (type(plan) is not AuthoredComposition or not isinstance(plan.placements, tuple)
            or not 2 <= len(plan.placements) <= 4):
        raise ValueError("Composition requires two to four typed chapter placements.")
    chapters = set()
    for row in plan.placements:
        if (type(row) is not CompositionPlacement or not _valid_title(row.chapter_title)
                or type(row.selection) not in _PREPARERS):
            raise ValueError("Composition requires a supported selection and exact final chapter title.")
        index = row.selection.chapter_index
        if type(index) is not int or index < 0 or index in chapters:
            raise ValueError("Composition placements require distinct valid final chapter indices.")
        chapters.add(index)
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
    if (type(payload) is not dict or payload.keys() != {"schema", "placements"} or payload["schema"] != _SCHEMA
            or type(payload["placements"]) is not list or not 2 <= len(payload["placements"]) <= 4):
        raise ValueError("Expected the v1 composition schema and two to four placements.")
    placements = []
    used = {path.name.casefold()}
    for row in payload["placements"]:
        if type(row) is not dict or row.keys() != {"kind", "chapter_title", "selection"}:
            raise ValueError("Expected kind, chapter_title, and selection only in each placement.")
        kind, name, title = row["kind"], row["selection"], row["chapter_title"]
        if (not isinstance(kind, str) or kind not in _LOADERS or not _valid_title(title)
                or not isinstance(name, str) or not _LOCAL_SELECTION.fullmatch(name)
                or name.casefold() in used or name[:-5].casefold() in _DEVICES):
            raise ValueError("Use supported kinds and distinct adjacent local selection JSON files.")
        used.add(name.casefold())
        placements.append(CompositionPlacement(title, _LOADERS[kind](path.parent / name)))
    plan = AuthoredComposition(tuple(placements))
    return AuthoredComposition(_placements(plan))


def validate_composition_source(source: str, plan: AuthoredComposition) -> None:
    """Check exact authored rows in raw source, not only after text processing."""
    source = source.replace("\r\n", "\n").replace("\r", "\n")
    for row in _placements(plan):
        selection = row.selection
        virtual = BookSplit("", [Chapter(selection.chapter_index, row.chapter_title, source)])
        prepare, _ = _PREPARERS[type(selection)]
        prepare(virtual, selection)


def prepare_authored_composition(book: BookSplit, plan: AuthoredComposition) -> tuple[dict[int, dict[int, str]], str]:
    blocks = {}
    styles: dict[str, None] = {}
    for row in _placements(plan):
        index = row.selection.chapter_index
        titles = [chapter.title for chapter in book.chapters if chapter.index == index]
        if titles != [row.chapter_title]:
            raise ValueError(f"Composition chapter title or index no longer matches at index {index}.")
        prepare, css = _PREPARERS[type(row.selection)]
        blocks[index] = prepare(book, row.selection)
        styles[css] = None
    return blocks, "".join(styles)
