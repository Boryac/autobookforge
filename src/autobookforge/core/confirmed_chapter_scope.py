"""Exact author-confirmed chapter scope for local editorial analysis and export."""
from __future__ import annotations

from bisect import bisect_right
from dataclasses import dataclass
from hashlib import sha256
import json
from unicodedata import category

from .boilerplate import fenced_code_rows
from .markers import CHAPTER, VOLUME, Marker, _iter_candidates, default_families

SCHEMA = "autobookforge.cross-chapter-repetition-scope.v1"
MAX_SOURCE = 4 * 1024 * 1024
MAX_LINES = 20_000
MAX_MANIFEST = 32 * 1024
MAX_CHAPTERS = 128
MAX_PROTECTED_RANGES = 64
_PROTECTED_KINDS = {"poetry", "citation", "code", "formula", "control", "other"}


def _unique_fields(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate declaration key")
        result[key] = value
    return result


def _has_control(line: str) -> bool:
    return any(category(c).startswith("C") or c in "\u2028\u2029" for c in line)


def _formula_rows(lines, already_protected):
    closer = None
    for index, line in enumerate(lines):
        if index in already_protected:
            continue
        marker = line.strip()
        if closer is not None:
            yield index
            if marker == closer:
                closer = None
        elif marker in {"$$", r"\["}:
            closer = "$$" if marker == "$$" else r"\]"
            yield index


def _line_records(raw: bytes, *, max_source=MAX_SOURCE, max_lines=MAX_LINES):
    if (type(raw) is not bytes or not raw or len(raw) > max_source or b"\x00" in raw
            or b"\r" in raw.replace(b"\r\n", b"")):
        raise ValueError(f"source must be nonempty UTF-8 TXT with LF or CRLF and at most {max_source} bytes")
    source = raw.decode("utf-8-sig")
    if source.count("\n") >= max_lines:
        raise ValueError("source line budget exceeded")
    lines, codepoints, rawbytes = [], [], []
    offset, byte_offset = 0, 3 if raw.startswith(b"\xef\xbb\xbf") else 0
    for row in source.split("\n"):
        lines.append(row.removesuffix("\r"))
        codepoints.append(offset)
        rawbytes.append(byte_offset)
        offset += len(row) + 1
        byte_offset += len(row.encode("utf-8")) + 1
    return lines, codepoints, rawbytes


def _scope(declared, pin, lines):
    if type(declared) is not bytes or not 0 < len(declared) <= MAX_MANIFEST:
        raise ValueError("scope manifest size exceeded")
    scope = json.loads(declared.decode("utf-8"), object_pairs_hook=_unique_fields)
    if (type(scope) is not dict or scope.keys() != {"schema", "source_sha256", "chapters", "protected_ranges"}
            or scope["schema"] != SCHEMA or scope["source_sha256"] != pin):
        raise ValueError("scope manifest does not bind the exact current source")
    entries = scope["chapters"]
    if type(entries) is not list or not 2 <= len(entries) <= MAX_CHAPTERS:
        raise ValueError("confirm at least two, at most 128 exact chapter headings")
    heads, last = [], 0
    for entry in entries:
        if type(entry) is not dict or entry.keys() != {"line", "heading"}:
            raise ValueError("each chapter requires its physical line and exact heading")
        position, text = entry["line"], entry["heading"]
        if (type(position) is not int or not last < position <= len(lines) or not isinstance(text, str)
                or not text.strip() or len(text) > 256 or _has_control(text) or lines[position - 1] != text):
            raise ValueError("chapter headings must match exact ordered physical source lines")
        heads.append(position - 1)
        last = position
    entries = scope["protected_ranges"]
    if type(entries) is not list or len(entries) > MAX_PROTECTED_RANGES:
        raise ValueError("protected-range budget exceeded")
    protected, last = set(), 0
    for entry in entries:
        if type(entry) is not dict or entry.keys() != {"start_line", "end_line", "kind"}:
            raise ValueError("each protected range requires start_line, end_line and kind")
        first, end, kind = entry["start_line"], entry["end_line"], entry["kind"]
        if (type(first) is not int or type(end) is not int or not last < first <= end <= len(lines)
                or not isinstance(kind, str) or kind not in _PROTECTED_KINDS):
            raise ValueError("protected ranges must be ordered, bounded and non-overlapping")
        protected.update(range(first - 1, end))
        last = end
    return heads, protected


@dataclass(frozen=True)
class ConfirmedChapterScope:
    lines: list[str]
    offsets: list[int]
    byte_offsets: list[int]
    codepoint_length: int
    source_sha256: str
    heads: list[int]
    chapters: list[tuple[int, int, int, int | None, Marker | None]]
    protected: set[int]
    authored_protected: set[int]


def confirmed_chapter_scope(
    raw: bytes, declared: bytes, *, max_source: int = MAX_SOURCE, max_lines: int = MAX_LINES,
) -> ConfirmedChapterScope:
    """Bind exact heading/boundary evidence without running review or changing source."""
    lines, offsets, byte_offsets = _line_records(raw, max_source=max_source, max_lines=max_lines)
    pin = sha256(raw).hexdigest()
    heads, authored_protected = _scope(declared, pin, lines)
    protected = authored_protected.copy()
    literal = set(fenced_code_rows(lines))
    literal.update(_formula_rows(lines, literal))
    protected.update(literal)
    confirmed = set(heads)
    if confirmed & protected:
        raise ValueError("a chapter heading overlaps a protected source range")
    markers = _iter_candidates([line if index not in literal else "" for index, line in enumerate(lines)],
                               default_families())
    if any(mark.kind == CHAPTER and mark.number is not None and mark.line not in confirmed for mark in markers):
        raise ValueError("a recognized numbered chapter heading was not confirmed")
    protected.update(mark.line for mark in markers)
    volume_heads = sorted(mark.line for mark in markers if mark.kind == VOLUME)
    if confirmed.intersection(volume_heads):
        raise ValueError("confirmed chapter heading is also a recognized volume heading")
    by_heading = {mark.line: mark for mark in markers}
    chapters = []
    for ordinal, (head, next_head) in enumerate(zip(heads, (*heads[1:], len(lines))), 1):
        volume_index = bisect_right(volume_heads, head)
        volume = volume_heads[volume_index - 1] if volume_index else None
        stop = min(next_head, volume_heads[volume_index]) if volume_index < len(volume_heads) else next_head
        chapters.append((ordinal, head, stop, volume, by_heading.get(head)))
    return ConfirmedChapterScope(
        lines, offsets, byte_offsets, offsets[-1] + len(lines[-1]), pin, heads, chapters, protected,
        authored_protected,
    )
