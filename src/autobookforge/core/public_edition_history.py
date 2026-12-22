"""Explicit author-declared public edition history; never inferred from Git or private logs."""
from dataclasses import dataclass
from datetime import date
from html import escape
import json
import os
from pathlib import Path
import re
from unicodedata import category
from .chapter_figure import _read_local_file

HISTORY_MANIFEST_LIMIT = 16 * 1024
HISTORY_PATH = "abf-edition-history.xhtml"
HISTORY_TITLE = "版本历史"
HISTORY_CSS = """
.abf-edition-history { max-width: 35em; margin: 2em auto; padding: 0 .7em; }
.abf-edition-history h1 { margin: 0 0 1.6em; text-align: center; }
.abf-edition-history > ol { list-style: none; padding: 0; margin: 0; }
.abf-edition-history > ol > li { border-inline-start: 2px solid rgba(40,112,112,.5);
    background: rgba(40,112,112,.07); padding: 1em 1.2em; margin: 0 0 1.1em;
    break-inside: avoid; overflow-wrap: anywhere; }
.abf-edition-history h2 { margin: 0; font-size: 1.25em; text-align: start; }
.abf-edition-history .abf-edition-date { font-size: .85em; margin: .2em 0 .65em; text-indent: 0; }
.abf-edition-history ul { padding-inline-start: 1.25em; margin: 0; }
.abf-edition-history ul > li { margin: .35em 0; }
"""


@dataclass(frozen=True)
class EditionEntry:
    version: str
    date: str
    changes: tuple[str, ...]


@dataclass(frozen=True)
class PublicEditionHistory:
    public: bool
    entries: tuple[EditionEntry, ...]


def _text(value, maximum):
    return (type(value) is str and bool(value) and value.strip() == value
            and len(value.encode("utf8")) <= maximum
            and not any(category(c).startswith("C") or c in "\u2028\u2029" for c in value))


def validate_public_history(history):
    if (type(history) is not PublicEditionHistory or history.public is not True
            or type(history.entries) is not tuple or not 2 <= len(history.entries) <= 8):
        raise ValueError("explicit public history needs two to eight author entries")
    versions = set()
    previous = None
    for entry in history.entries:
        if (type(entry) is not EditionEntry or not _text(entry.version, 96)
                or entry.version in versions or type(entry.changes) is not tuple
                or not 1 <= len(entry.changes) <= 5 or not all(_text(x, 360) for x in entry.changes)
                or type(entry.date) is not str or not re.fullmatch(r"[0-9]{4}-[0-9]{2}-[0-9]{2}", entry.date)):
            raise ValueError("invalid explicit public version, date or change list")
        current = date.fromisoformat(entry.date)
        if previous is not None and current < previous:
            raise ValueError("edition history dates must remain author-supplied chronological order")
        versions.add(entry.version)
        previous = current
    return history


def load_public_edition_history(path):
    if os.fspath(path).startswith(("//", "\\\\")) or Path(path).suffix.lower() != ".json":
        raise ValueError("public history must be a local JSON file")

    return parse_public_edition_history(_read_local_file(Path(path), HISTORY_MANIFEST_LIMIT))


def parse_public_edition_history(raw: bytes) -> PublicEditionHistory:
    if type(raw) is not bytes or not 0 < len(raw) <= HISTORY_MANIFEST_LIMIT:
        raise ValueError("history JSON outside local byte bounds")

    def unique(pairs):
        result = dict(pairs)
        if len(result) != len(pairs):
            raise ValueError("duplicate history field")
        return result

    try:
        data = json.loads(raw.decode("utf8"), object_pairs_hook=unique)
    except (UnicodeError, json.JSONDecodeError, RecursionError) as error:
        raise ValueError("invalid history JSON") from error
    if (type(data) is not dict or set(data) != {"schema", "public", "entries"}
            or data["schema"] != "autobookforge.public-edition-history.v1"
            or type(data["entries"]) is not list):
        raise ValueError("expected explicit public history schema")
    rows = []
    for row in data["entries"]:
        if type(row) is not dict or set(row) != {"version", "date", "changes"} or type(row["changes"]) is not list:
            raise ValueError("history entries contain only public version, date and changes")
        rows.append(EditionEntry(row["version"], row["date"], tuple(row["changes"])))
    return validate_public_history(PublicEditionHistory(data["public"], tuple(rows)))


def render_public_history(history):
    validate_public_history(history)
    entries = []
    for row in history.entries:
        changes = "".join(f"<li>{escape(x)}</li>" for x in row.changes)
        entries.append(f'<li><h2>{escape(row.version)}</h2><p class="abf-edition-date">{escape(row.date)}</p><ul>{changes}</ul></li>')
    return f'<section class="abf-edition-history"><h1>{HISTORY_TITLE}</h1><ol>{"".join(entries)}</ol></section>'
