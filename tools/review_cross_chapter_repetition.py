"""Review repeated lines, identical chapter bodies and observed numbering over confirmed headings."""
from __future__ import annotations

import argparse
from collections import defaultdict
from hashlib import sha256
import json
from pathlib import Path
import re
import sys

from autobookforge.core.boilerplate import AdConfig, is_protected_watermark_line
from autobookforge.core.markers import CHAPTER
from autobookforge.core.confirmed_chapter_scope import (
    SCHEMA, MAX_SOURCE, MAX_LINES, MAX_MANIFEST, MAX_CHAPTERS, MAX_PROTECTED_RANGES,
    ConfirmedChapterScope, _has_control, confirmed_chapter_scope,
)
from editorial_proposal import read_bounded, write_new

MAX_FINDINGS = 32
MAX_LOCATIONS = 24
MIN_VISIBLE_CHARS = 8
_AUTHORED_ROW = re.compile(
    r"^\s*(?:(?:资料来源|材料来源|资料出处)\s*[：:]|"
    r"[^\s，。！？：:]{1,24}\s*[：:]\s*(?:“.+”|「.+」|『.+』|\".+\")\s*$|"
    r"(?:\[\[[A-Z][A-Z0-9_-]{1,31}\]\]|\{\{[A-Z][A-Z0-9_-]{1,31}\}\})\s*$)"
)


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
