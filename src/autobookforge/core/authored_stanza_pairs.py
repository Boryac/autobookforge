"""Explicit facing stanzas with independent hard lines and language direction."""

from dataclasses import dataclass
from html import escape
import json
from pathlib import Path
import re
from unicodedata import category

from .chapter_figure import _read_local_file
from .literal_fences import CODE_FENCE_RE, closed_code_fences
from .splitter import BookSplit

STANZA_PAIR_SCHEMA = "autobookforge.author-stanza-pairs.v1"
_MAX_BYTES = 32 * 1024
_LANG = re.compile(r"[A-Za-z]{2,3}(?:-[A-Za-z0-9]{2,8})*", re.ASCII)


@dataclass(frozen=True)
class AuthoredStanza:
    label: str
    lang: str
    dir: str
    lines: tuple[str, ...]


@dataclass(frozen=True)
class StanzaPair:
    heading: str
    source: AuthoredStanza
    translation: AuthoredStanza


@dataclass(frozen=True)
class StanzaPairsSelection:
    chapter_index: int
    pairs: tuple[StanzaPair, ...]


def _literal(value: object, limit: int) -> bool:
    return (isinstance(value, str) and 0 < len(value) <= limit and value == value.strip()
            and len(value.splitlines()) == 1 and all(not category(c).startswith("C") for c in value))


def _authored_rows(spec: StanzaPairsSelection) -> tuple[str, ...]:
    if (type(spec) is not StanzaPairsSelection or type(spec.chapter_index) is not int
        or spec.chapter_index < 0 or type(spec.pairs) is not tuple or not 2 <= len(spec.pairs) <= 4):
        raise ValueError("Facing stanzas require an exact chapter and two to four literal pairs.")
    fields = []
    headings = set()
    for pair in spec.pairs:
        if type(pair) is not StanzaPair or not _literal(pair.heading, 160) or pair.heading in headings:
            raise ValueError("Each stanza pair needs a distinct exact source heading.")
        headings.add(pair.heading)
        fields.append(pair.heading)
        for pane in (pair.source, pair.translation):
            if (type(pane) is not AuthoredStanza or not _literal(pane.label, 160)
                or not isinstance(pane.lang, str) or len(pane.lang) > 35 or not _LANG.fullmatch(pane.lang)
                or pane.dir not in ("ltr", "rtl") or type(pane.lines) is not tuple
                or not 1 <= len(pane.lines) <= 8 or not all(_literal(line, 400) for line in pane.lines)):
                raise ValueError("Each stanza needs literal label/lines plus explicit simple lang and ltr/rtl.")
            fields.extend((pane.label, *pane.lines))
        if (pair.source.lang.casefold() == pair.translation.lang.casefold()
            or pair.source.label == pair.translation.label):
            raise ValueError("The facing stanzas need distinct language tags and side labels.")
    return tuple(fields)


def parse_stanza_pairs(raw: bytes) -> StanzaPairsSelection:
    if type(raw) is not bytes or not 0 < len(raw) <= _MAX_BYTES:
        raise ValueError("Facing stanza declaration exceeds the local byte limit.")

    def unique(pairs):
        obj = {}
        for key, value in pairs:
            if key in obj:
                raise ValueError("Duplicate stanza pair field.")
            obj[key] = value
        return obj

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 facing stanza declaration.") from exc
    if (type(data) is not dict or data.keys() != {"schema", "chapter_index", "pairs"}
        or data["schema"] != STANZA_PAIR_SCHEMA or type(data["pairs"]) is not list
        or not 2 <= len(data["pairs"]) <= 4):
        raise ValueError("Invalid exact stanza-pair schema.")

    def stanza(obj):
        if (type(obj) is not dict or obj.keys() != {"label", "lang", "dir", "lines"}
            or type(obj["lines"]) is not list or not 1 <= len(obj["lines"]) <= 8):
            raise ValueError("A facing stanza needs an exact object of label, lang, dir and lines.")
        return AuthoredStanza(obj["label"], obj["lang"], obj["dir"], tuple(obj["lines"]))

    pairs = []
    for entry in data["pairs"]:
        if type(entry) is not dict or entry.keys() != {"heading", "source", "translation"}:
            raise ValueError("A stanza pair needs two author-selected stanzas and their literal heading.")
        pairs.append(StanzaPair(entry["heading"], stanza(entry["source"]), stanza(entry["translation"])))
    selection = StanzaPairsSelection(data["chapter_index"], tuple(pairs))
    _authored_rows(selection)
    return selection


def load_stanza_pairs(path: str | Path) -> StanzaPairsSelection:
    file = Path(path)
    if file.suffix.lower() != ".json" or file.as_posix().startswith("//"):
        raise ValueError("Facing stanza declarations must be local JSON.")
    return parse_stanza_pairs(_read_local_file(file, _MAX_BYTES))


def locate_stanza_pairs(text: str, selection: StanzaPairsSelection) -> tuple[int, ...]:
    """Pin exact raw physical rows with no whitespace repair or inferred pairings."""
    expected = _authored_rows(selection)
    lines = text.replace("\r\n", "\n").replace("\r", "\n").split("\n")
    starts = [i for i, row in enumerate(lines) if row == expected[0]]
    if len(starts) != 1:
        raise ValueError("Facing stanzas need one unique first pair heading.")
    start = starts[0]
    end = start + len(expected)
    if tuple(lines[start:end]) != expected:
        raise ValueError("Facing stanza rows must follow unique exact source order.")
    fences = closed_code_fences(lines)
    if any(a < end and b >= start for a, b in fences.items()):
        raise ValueError("Cannot project stanzas from fenced code.")
    cursor = 0
    while cursor < end:
        if cursor in fences:
            cursor = fences[cursor] + 1
            continue
        if CODE_FENCE_RE.match(lines[cursor]):
            raise ValueError("Facing stanzas have ambiguous code-fence context.")
        cursor += 1
    return tuple(range(start, end))


def prepare_stanza_pairs(book: BookSplit, selection: StanzaPairsSelection) -> dict[int, str]:
    """Return exactly the source-owned replacements; ordinary text stays in the caller."""
    _authored_rows(selection)
    chapters = [chapter for chapter in book.chapters if chapter.index == selection.chapter_index]
    if len(chapters) != 1:
        raise ValueError("Facing stanzas require one exact selected chapter.")
    span = locate_stanza_pairs(chapters[0].content, selection)
    fragments = []
    for index, pair in enumerate(selection.pairs, 1):
        label_id = f"abf-stanza-{selection.chapter_index:04d}-{index}"
        sides = []
        for side, pane in (("source", pair.source), ("translation", pair.translation)):
            side_id = f"{label_id}-{side}"
            lines = "<br />".join(f'<span class="abf-stanza-line">{escape(line)}</span>' for line in pane.lines)
            sides.append(
                f'<section class="abf-stanza-pane" lang="{pane.lang}" xml:lang="{pane.lang}" dir="{pane.dir}" '
                f'aria-labelledby="{side_id}"><h3 id="{side_id}">{escape(pane.label)}</h3>'
                f'<p class="abf-stanza-lines">{lines}</p></section>'
            )
        fragments.append(
            f'<section class="abf-stanza-pair" aria-labelledby="{label_id}">'
            f'<h2 id="{label_id}">{escape(pair.heading)}</h2>'
            f'<div class="abf-stanza-rails">{"".join(sides)}</div></section>'
        )
    blocks = dict.fromkeys(span, "")
    blocks[span[0]] = f'<div class="abf-stanza-pairs">{"".join(fragments)}</div>'
    return blocks
