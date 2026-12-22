"""An exact, author-declared dramatis personae leaf; no inferred cast or links."""

from dataclasses import dataclass
from html import escape
import json
from pathlib import Path
from unicodedata import category

from .chapter_figure import _read_local_file
from .literal_fences import CODE_FENCE_RE, closed_code_fences
from .splitter import BookSplit

CASTFOLIO_SCHEMA = "autobookforge.author-castfolio.v1"
CASTFOLIO_PATH = "abf-dramatis-personae.xhtml"
CASTFOLIO_VOCAB = "https://www.daisy.org/z3998/2012/vocab/structure/"
_CASTFOLIO_MAX_BYTES = 32 * 1024
_EPUB_NS = "http://www.idpf.org/2007/ops"


@dataclass(frozen=True)
class CastMember:
    name: str
    role: str


@dataclass(frozen=True)
class CastGroup:
    heading: str
    members: tuple[CastMember, ...]


@dataclass(frozen=True)
class CastfolioSelection:
    first_chapter_title: str
    heading: str
    groups: tuple[CastGroup, ...]


@dataclass(frozen=True)
class PreparedCastfolio:
    source_chapter_index: int
    consume_rows: tuple[int, ...]
    title: str
    markup: str
    path: str = CASTFOLIO_PATH
    epub_prefix: str = "z3998: " + CASTFOLIO_VOCAB


def _literal(value: object, limit: int = 160) -> bool:
    return (isinstance(value, str) and 0 < len(value) <= limit and value == value.strip()
            and len(value.splitlines()) == 1 and all(not category(c).startswith("C") for c in value))


def _roster_rows(spec: CastfolioSelection) -> tuple[str, ...]:
    if (type(spec) is not CastfolioSelection or not _literal(spec.first_chapter_title)
            or not _literal(spec.heading) or spec.heading == spec.first_chapter_title
            or type(spec.groups) is not tuple or not 2 <= len(spec.groups) <= 5):
        raise ValueError("Castfolio requires an exact first-act title, roster heading and two to five groups.")
    rows = [spec.heading]
    headings = {spec.heading, spec.first_chapter_title}
    names = set()
    for group in spec.groups:
        if (type(group) is not CastGroup or not _literal(group.heading) or group.heading in headings
            or type(group.members) is not tuple or not 1 <= len(group.members) <= 8):
            raise ValueError("Cast group requires a distinct literal heading and one to eight members.")
        headings.add(group.heading)
        rows.append(group.heading)
        for member in group.members:
            if (type(member) is not CastMember or not _literal(member.name)
                or not _literal(member.role, 320) or member.name in names):
                raise ValueError("Each cast member needs a unique exact name and literal role wording.")
            names.add(member.name)
            rows.extend((member.name, member.role))
    if len(names) > 24 or names & headings:
        raise ValueError("Castfolio admits up to 24 distinct people with names distinct from headings.")
    return tuple(rows)


def parse_castfolio(raw: bytes) -> CastfolioSelection:
    if type(raw) is not bytes or not 0 < len(raw) <= _CASTFOLIO_MAX_BYTES:
        raise ValueError("Castfolio requires a bounded UTF-8 JSON declaration.")

    def unique(pairs):
        out = {}
        for key, value in pairs:
            if key in out:
                raise ValueError("Duplicate Castfolio field.")
            out[key] = value
        return out

    try:
        obj = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 Castfolio declaration.") from exc
    if (type(obj) is not dict or obj.keys() != {"schema", "first_chapter_title", "heading", "groups"}
        or obj["schema"] != CASTFOLIO_SCHEMA or type(obj["groups"]) is not list
        or not 2 <= len(obj["groups"]) <= 5):
        raise ValueError("Invalid Castfolio declaration shape.")
    groups = []
    for group in obj["groups"]:
        if (type(group) is not dict or group.keys() != {"heading", "members"}
            or type(group["members"]) is not list or not 1 <= len(group["members"]) <= 8
            or any(type(entry) is not dict or entry.keys() != {"name", "role"} for entry in group["members"])):
            raise ValueError("Invalid Castfolio group declaration.")
        groups.append(CastGroup(group["heading"], tuple(CastMember(**entry) for entry in group["members"])))
    selection = CastfolioSelection(obj["first_chapter_title"], obj["heading"], tuple(groups))
    _roster_rows(selection)
    return selection


def load_castfolio(path: str | Path) -> CastfolioSelection:
    file = Path(path)
    if file.suffix.lower() != ".json" or file.as_posix().startswith("//"):
        raise ValueError("Castfolio requires local JSON.")
    return parse_castfolio(_read_local_file(file, _CASTFOLIO_MAX_BYTES))


def _lines(text: str) -> list[str]:
    return text.replace("\r\n", "\n").replace("\r", "\n").split("\n")


def _unique_span(lines: list[str], spec: CastfolioSelection) -> tuple[int, ...]:
    expected = _roster_rows(spec)
    found = [i for i, row in enumerate(lines) if row == spec.heading]
    if len(found) != 1:
        raise ValueError("Castfolio needs exactly one literal roster heading in source.")
    start = found[0]
    stop = start + len(expected)
    if tuple(lines[start:stop]) != expected:
        raise ValueError("Castfolio roster rows do not match exactly in source order.")
    closed = closed_code_fences(lines)
    if any(a < stop and b >= start for a, b in closed.items()):
        raise ValueError("Castfolio cannot use rows from fenced code.")
    # Complete preceding fences are safe; any remaining marker before the roster ends is ambiguous.
    cursor = 0
    while cursor < stop:
        if cursor in closed:
            cursor = closed[cursor] + 1
            continue
        if CODE_FENCE_RE.match(lines[cursor]):
            raise ValueError("Castfolio has ambiguous literal fence context.")
        cursor += 1
    return tuple(range(start, stop))


def locate_castfolio_source(text: str, selection: CastfolioSelection) -> tuple[int, ...]:
    """Pin original physical rows for preservation before cleanup (never consume the act title)."""
    lines = _lines(text)
    indexes = _unique_span(lines, selection)
    title_rows = [i for i, row in enumerate(lines) if row == selection.first_chapter_title]
    previous = next((i for i in range(indexes[0] - 1, -1, -1) if lines[i].strip()), None)
    if len(title_rows) != 1 or title_rows[0] != previous:
        raise ValueError("Castfolio must immediately follow the unique author-specified first act title.")
    return indexes


def prepare_castfolio(book: BookSplit, selection: CastfolioSelection) -> PreparedCastfolio:
    """Build the standalone frontmatter fragment and the exact first-act rows it replaces."""
    _roster_rows(selection)
    if not book.chapters or book.chapters[0].title != selection.first_chapter_title:
        raise ValueError("Castfolio requires the first rendered chapter to match the declared act title.")
    first = book.chapters[0]
    if type(first.index) is not int or first.index < 0 or sum(ch.index == first.index for ch in book.chapters) != 1:
        raise ValueError("Castfolio needs a unique first chapter identity.")
    lines = _lines(first.content)
    indexes = _unique_span(lines, selection)
    if (any(row.strip() for row in lines[:indexes[0]]) or not any(row.strip() for row in lines[indexes[-1]+1:])
        or any(selection.heading in _lines(ch.content) for ch in book.chapters[1:])):
        raise ValueError("Castfolio requires an opening roster followed by actual first-act prose, with no duplicate roster.")
    groups = []
    for i, group in enumerate(selection.groups, 1):
        group_id = f"abf-cast-group-{i:02d}"
        items = "".join(
            f'<li><p class="abf-cast-name">{escape(person.name)}</p>'
            f'<p class="abf-cast-role">{escape(person.role)}</p></li>' for person in group.members
        )
        groups.append(
            f'<section class="abf-cast-group" aria-labelledby="{group_id}">'
            f'<h2 id="{group_id}">{escape(group.heading)}</h2><ul>{items}</ul></section>'
        )
    markup = (
        f'<section xmlns:epub="{_EPUB_NS}" epub:type="frontmatter z3998:dramatis-personae" '
        f'class="abf-cast-roster" aria-labelledby="abf-cast-title"><h1 id="abf-cast-title">'
        f'{escape(selection.heading)}</h1>{"".join(groups)}</section>'
    )
    return PreparedCastfolio(first.index, indexes, selection.heading, markup)
