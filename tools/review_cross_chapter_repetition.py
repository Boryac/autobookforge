"""Review repeated lines, identical chapter bodies and observed numbering over confirmed headings."""
from __future__ import annotations

import argparse
from bisect import bisect_right
from collections import defaultdict
from dataclasses import dataclass
from hashlib import sha256
import json
from pathlib import Path
import re
import sys
from unicodedata import category

from autobookforge.core.boilerplate import AdConfig, fenced_code_rows, is_protected_watermark_line
from autobookforge.core.markers import CHAPTER, VOLUME, Marker, _iter_candidates, default_families
from check_publisher_asset import unique_fields
from editorial_proposal import MAX_SOURCE, read_bounded, write_new
from review_story_events import MAX_LINES, MAX_MANIFEST

SCHEMA = "autobookforge.cross-chapter-repetition-scope.v1"
MAX_CHAPTERS = 128
MAX_PROTECTED_RANGES = 64
MAX_FINDINGS = 32
MAX_LOCATIONS = 24
MIN_VISIBLE_CHARS = 8
_PROTECTED_KINDS = {"poetry", "citation", "code", "formula", "control", "other"}
_AUTHORED_ROW = re.compile(
    r"^\s*(?:(?:资料来源|材料来源|资料出处)\s*[：:]|"
    r"[^\s，。！？：:]{1,24}\s*[：:]\s*(?:“.+”|「.+」|『.+』|\".+\")\s*$|"
    r"(?:\[\[[A-Z][A-Z0-9_-]{1,31}\]\]|\{\{[A-Z][A-Z0-9_-]{1,31}\}\})\s*$)"
)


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
    scope = json.loads(declared.decode("utf-8"), object_pairs_hook=unique_fields)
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


def _confirmed_numbering(chapters, location):
    by_volume = defaultdict(list)
    for ordinal, head, _, volume, mark in chapters:
        by_volume[volume].append((ordinal, head, mark))
    compared, held, findings = 0, [], []
    for volume, members in by_volume.items():
        scope = {"volume_heading_line": None if volume is None else volume + 1}
        if any(mark is None or mark.kind != CHAPTER or mark.number is None for _, _, mark in members):
            held.append(dict(scope, reason="unparsed_confirmed_chapter_number",
                             chapter_ordinal=next(ordinal for ordinal, _, mark in members
                                                  if mark is None or mark.kind != CHAPTER or mark.number is None)))
            continue
        if len({mark.family.name for _, _, mark in members}) != 1:
            held.append(dict(scope, reason="mixed_confirmed_numbering_families",
                             first_chapter_ordinal=members[0][0]))
            continue
        if len(members) < 2:
            continue
        compared += 1

        def point(member):
            ordinal, head, mark = member
            return {"chapter_ordinal": ordinal, "printed_number": mark.number, **location(head)}

        by_number = {}
        previous = high = None
        for member in members:
            number = member[2].number
            if number in by_number:
                findings.append(dict(scope, code="duplicate_number",
                                     earlier=point(by_number[number]), current=point(member)))
            elif high is not None and number < high[2].number:
                findings.append(dict(scope, code="backward_number", earlier=point(high), current=point(member)))
            elif previous is not None and number > previous[2].number + 1:
                findings.append(dict(scope, code="observed_forward_jump",
                                     earlier=point(previous), current=point(member),
                                     labels_skipped_in_this_transition=number - previous[2].number - 1))
            by_number.setdefault(number, member)
            if high is None or number > high[2].number:
                high = member
            previous = member
    findings.sort(key=lambda row: row["current"]["line"])
    return {"disposition": "observed_labels_only_not_missing_chapter_intent",
            "compared_scopes": compared, "held_scopes": held,
            "findings_truncated": len(findings) > MAX_FINDINGS, "findings": findings[:MAX_FINDINGS]}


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


def inspect_cross_chapter(raw: bytes, declared: bytes) -> dict:
    scope = confirmed_chapter_scope(raw, declared)
    lines, offsets, byte_offsets = scope.lines, scope.offsets, scope.byte_offsets
    chapters, heads, protected = scope.chapters, scope.heads, scope.protected
    confirmed = set(heads)
    pin = scope.source_sha256

    def location(index):
        return {"line": index + 1, "start": offsets[index], "end": offsets[index] + len(lines[index]),
                "byte_start": byte_offsets[index], "byte_end": byte_offsets[index] + len(lines[index].encode("utf-8"))}

    occurrences = defaultdict(list)
    rules = AdConfig()
    for ordinal, head, stop, _, _ in chapters:
        for index in range(head + 1, stop):
            line = lines[index]
            if index in protected or len(line) < MIN_VISIBLE_CHARS:
                continue
            if _has_control(line) or _AUTHORED_ROW.match(line) or is_protected_watermark_line(line, rules):
                protected.add(index)
                continue
            if sum(not c.isspace() for c in line) >= MIN_VISIBLE_CHARS:
                occurrences[line].append((ordinal, index))

    groups = []
    for text, locations in occurrences.items():
        first_by_chapter = {}
        for chapter, index in locations:
            first_by_chapter.setdefault(chapter, index)
        if len(first_by_chapter) >= 2:
            groups.append((text, locations, first_by_chapter))
    groups.sort(key=lambda group: (-len(group[2]), -len(group[1]), group[1][0][1]))

    findings = []
    for text, locations, first_by_chapter in groups[:MAX_FINDINGS]:
        sampled = list(first_by_chapter.items())[:MAX_LOCATIONS]
        if len(sampled) < MAX_LOCATIONS:
            first_hits = set(sampled)
            sampled.extend([hit for hit in locations if hit not in first_hits][:MAX_LOCATIONS - len(sampled)])
        findings.append({
            "code": "exact_full_line_cross_chapter",
            "line_sha256": sha256(text.encode("utf-8")).hexdigest(),
            "chapter_count": len(first_by_chapter),
            "occurrence_count": len(locations),
            "locations_truncated": len(sampled) < len(locations),
            "locations": [{"chapter_ordinal": ordinal, **location(index)} for ordinal, index in sorted(sampled)],
        })
    by_body = defaultdict(list)
    for ordinal, head, stop, _, mark in chapters:
        if not any(lines[index].strip() for index in range(head + 1, stop)):
            continue
        byte_start = byte_offsets[head + 1]
        byte_end = byte_offsets[stop] if stop < len(lines) else len(raw)
        # The dictionary keys are actual source bytes, not inferred or normalized text.
        body = raw[byte_start:byte_end]
        by_body[body].append({
            "chapter_ordinal": ordinal, "original_heading": lines[head],
            "title": mark.title if mark is not None and mark.title else lines[head],
            "heading": location(head), "body": {"byte_start": byte_start, "byte_end": byte_end},
        })
    duplicate_groups = [(body, matches) for body, matches in by_body.items() if len(matches) > 1]
    return {
        "kind": "cross-chapter-repetition-review-v1", "source_sha256": pin,
        "sidecar_sha256": sha256(declared).hexdigest(),
        "source_basis": "utf8_input_after_optional_bom", "offset_unit": "unicode_code_point",
        "byte_offset_basis": "original_utf8_input_including_optional_bom",
        "disposition": "review_only_not_an_advertisement_verdict_or_delete_action",
        "chapters": [{"chapter_ordinal": i, **location(index)} for i, index in enumerate(heads, 1)],
        "protected_line_count": len(protected - confirmed),
        "findings_truncated": len(groups) > MAX_FINDINGS, "findings": findings,
        "duplicate_chapters": {
            "disposition": "exact_body_bytes_only_no_merge_or_reordering",
            "findings_truncated": len(duplicate_groups) > MAX_FINDINGS,
            "findings": [
                {"code": "exact_duplicate_chapter_body", "body_sha256": sha256(body).hexdigest(),
                 "body_byte_count": len(body), "chapter_count": len(matches),
                 "locations_truncated": len(matches) > MAX_LOCATIONS, "chapters": matches[:MAX_LOCATIONS]}
                for body, matches in duplicate_groups[:MAX_FINDINGS]
            ],
        },
        "confirmed_numbering": _confirmed_numbering(chapters, location),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("scope", type=Path)
    parser.add_argument("output", type=Path, help="new local JSON evidence, never the manuscript")
    args = parser.parse_args()
    try:
        if (args.source.suffix.lower() != ".txt" or args.scope.suffix.lower() != ".json"
                or args.output.suffix.lower() != ".json"):
            raise ValueError("choose explicit TXT source, JSON scope and a new JSON report")
        evidence = inspect_cross_chapter(read_bounded(args.source, MAX_SOURCE), read_bounded(args.scope, MAX_MANIFEST))
        write_new(args.output, (json.dumps(evidence, ensure_ascii=True, indent=2) + "\n").encode("utf-8"))
    except (ValueError, OSError, RecursionError) as error:
        print(f"Cross-chapter repetition review refused: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
