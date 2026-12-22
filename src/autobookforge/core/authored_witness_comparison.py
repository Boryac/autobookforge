"""One exact two-witness comparison selected from the authored manuscript."""
from collections import deque
from dataclasses import dataclass
from html import escape
import json
from pathlib import Path
from unicodedata import category

from .chapter_figure import _read_local_file
from .literal_fences import closed_code_fences
from .splitter import BookSplit

WITNESS_COMPARISON_MANIFEST_LIMIT = 12 * 1024


@dataclass(frozen=True)
class WitnessReading:
    label: str
    reading: str


@dataclass(frozen=True)
class WitnessDecision:
    statement: str
    reason: str


@dataclass(frozen=True)
class AuthoredWitnessComparison:
    chapter_index: int
    heading: str
    witnesses: tuple[WitnessReading, WitnessReading]
    decision: WitnessDecision | None = None


def _literal(value: object, maximum: int) -> bool:
    return (isinstance(value, str) and 0 < len(value) <= maximum
            and value == value.strip() and len(value.splitlines()) == 1
            and not any(category(char).startswith("C") for char in value))


def authored_witness_rows(spec: AuthoredWitnessComparison) -> tuple[str, ...]:
    """Emit exact source lines, never normalizing or choosing a reading."""
    if type(spec) is not AuthoredWitnessComparison or type(spec.chapter_index) is not int or spec.chapter_index < 0:
        raise ValueError("Witness comparison requires one exact non-negative chapter index.")
    if not _literal(spec.heading, 140) or type(spec.witnesses) is not tuple or len(spec.witnesses) != 2:
        raise ValueError("Witness comparison needs one authored heading and exactly two witnesses.")
    first, second = spec.witnesses
    if any(type(witness) is not WitnessReading or not _literal(witness.label, 120)
           or not _literal(witness.reading, 600) for witness in spec.witnesses):
        raise ValueError("Witness labels and readings must be bounded, explicit single lines.")
    if first.label == second.label or first.reading == second.reading:
        raise ValueError("Witness comparison needs distinct labels and different readings.")
    rows = (spec.heading, first.label, first.reading, second.label, second.reading)
    if spec.decision is None:
        return rows
    if (type(spec.decision) is not WitnessDecision or not _literal(spec.decision.statement, 320)
            or not _literal(spec.decision.reason, 600)):
        raise ValueError("An optional editorial decision needs both authored statement and reason.")
    return (*rows, spec.decision.statement, spec.decision.reason)


def parse_authored_witness_comparison(raw: bytes) -> AuthoredWitnessComparison:
    if type(raw) is not bytes or not 0 < len(raw) <= WITNESS_COMPARISON_MANIFEST_LIMIT:
        raise ValueError("Witness comparison declaration exceeds local bounds.")

    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate witness comparison field.")
            fields[key] = value
        return fields

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 witness comparison declaration.") from exc
    required = {"chapter_index", "heading", "witnesses"}
    if type(data) is not dict or data.keys() not in (required, required | {"decision"}):
        raise ValueError("Expected chapter_index, heading, witnesses and optional decision only.")
    witnesses = data["witnesses"]
    if (type(witnesses) is not list or len(witnesses) != 2 or any(
        type(row) is not dict or row.keys() != {"label", "reading"} for row in witnesses
    )):
        raise ValueError("Declare exactly two ordered witnesses with label and reading only.")
    decision = None
    if "decision" in data:
        row = data["decision"]
        if type(row) is not dict or row.keys() != {"statement", "reason"}:
            raise ValueError("An optional editorial decision needs explicit statement and reason.")
        decision = WitnessDecision(**row)
    result = AuthoredWitnessComparison(
        data["chapter_index"], data["heading"],
        (WitnessReading(**witnesses[0]), WitnessReading(**witnesses[1])), decision,
    )
    authored_witness_rows(result)
    return result


def load_authored_witness_comparison(path: str | Path) -> AuthoredWitnessComparison:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Witness comparison requires one local JSON declaration.")
    return parse_authored_witness_comparison(_read_local_file(path, WITNESS_COMPARISON_MANIFEST_LIMIT))


def locate_authored_witness_rows(text: str, spec: AuthoredWitnessComparison) -> range:
    """Require a unique exact raw selection outside code before cleanup."""
    expected = authored_witness_rows(spec)
    lines = text.replace("\r\n", "\n").replace("\r", "\n").split("\n")
    window = deque(maxlen=len(expected))
    selected = None
    for index, row in enumerate(lines):
        if not row.strip():
            continue
        window.append((index, row))
        if row != expected[-1] or tuple(value for _, value in window) != expected:
            continue
        if selected is not None:
            raise ValueError("Witness comparison needs one exact contiguous match, not duplicate source sequences.")
        selected = range(window[0][0], index + 1)
    if selected is None or any(start < selected.stop and end >= selected.start
                               for start, end in closed_code_fences(lines).items()):
        raise ValueError("Witness comparison needs one exact contiguous match in the original source outside code.")
    return selected


def prepare_authored_witness_comparison(book: BookSplit, spec: AuthoredWitnessComparison) -> dict[int, str]:
    """Render only the single uniquely matched source sequence; preserve all other rows."""
    chapters = [chapter for chapter in book.chapters if chapter.index == spec.chapter_index]
    if len(chapters) != 1:
        raise ValueError("Witness comparison requires one exact chapter.")
    content = chapters[0].content
    span = locate_authored_witness_rows(content, spec)
    lines = content.replace("\r\n", "\n").replace("\r", "\n").split("\n")
    selected = [(index, lines[index]) for index in span if lines[index].strip()]
    sections = (
        f'<section class="abf-witness-reading" aria-labelledby="abf-witness-label-{index}">'
        f'<h3 id="abf-witness-label-{index}">{escape(witness.label)}</h3>'
        f'<p>{escape(witness.reading)}</p></section>'
        for index, witness in enumerate(spec.witnesses, start=1)
    )
    decision = ""
    if spec.decision is not None:
        decision = (
            '<aside class="abf-witness-decision" aria-labelledby="abf-witness-decision-title">'
            '<h3 id="abf-witness-decision-title">编校意见</h3>'
            f'<p class="abf-witness-statement">{escape(spec.decision.statement)}</p>'
            f'<p class="abf-witness-reason">{escape(spec.decision.reason)}</p></aside>'
        )
    fragment = (
        '<section class="abf-witness-comparison" aria-labelledby="abf-witness-title">'
        f'<h2 id="abf-witness-title">{escape(spec.heading)}</h2>{"".join(sections)}{decision}</section>'
    )
    blocks = dict.fromkeys((index for index, _ in selected), "")
    blocks[selected[0][0]] = fragment
    return blocks
