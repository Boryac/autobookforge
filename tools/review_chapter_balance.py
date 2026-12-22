"""Suggest a review-only existing paragraph break in an unusually long chapter."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
from statistics import median
import sys

from autobookforge.core.markers import CHAPTER, _iter_candidates, default_families
from editorial_proposal import MAX_SOURCE, read_bounded, write_new


MAX_LINES = 20_000
MAX_CHAPTERS = 128
MAX_FINDINGS = 8
MIN_LONG_CHARS = 1_200


def chapter_balance(source: bytes) -> dict:
    if len(source) > MAX_SOURCE or b"\x00" in source or b"\r" in source.replace(b"\r\n", b""):
        raise ValueError("source must be UTF-8 TXT with LF or CRLF and at most 4 MiB")
    text = source.decode("utf-8-sig")
    report = {
        "kind": "chapter-balance-review-v1",
        "source_sha256": hashlib.sha256(source).hexdigest(),
        "source_basis": "utf8_input_after_optional_bom",
        "offset_unit": "unicode_code_point",
        "disposition": "review_only_ignore_if_not_useful",
        "state": "not_assessed",
        "findings": [],
    }

    def withhold(reason):
        report["reason"] = reason
        return report

    if text.count("\n") >= MAX_LINES:
        return withhold("physical_line_limit")
    lines = text.split("\n")
    starts = []
    offset = 0
    for line in lines:
        starts.append(offset)
        offset += len(line) + 1
    view = [line.removesuffix("\r") for line in lines]

    families = [family for family in default_families()
                if family.kind != CHAPTER or family.name in {"chap_di", "chap_zhang_en", "chap_special"}]
    # The normal discovery stage may drop duplicated or regressing headings.
    # For advisory scopes, reject those candidates rather than merge their prose.
    marks = _iter_candidates(view, families)
    if not 3 <= len(marks) <= MAX_CHAPTERS:
        return withhold("needs_three_to_128_explicit_chapters")
    if any(mark.kind != CHAPTER or mark.number is None for mark in marks):
        return withhold("mixed_chapter_volume_or_section_markers")
    if len({mark.family.name for mark in marks}) != 1 or any(
        right.number != left.number + 1 for left, right in zip(marks, marks[1:])
    ):
        return withhold("requires_one_consecutively_numbered_chapter_family")

    bodies = []
    for i, mark in enumerate(marks):
        end = marks[i + 1].line if i + 1 < len(marks) else len(view)
        paragraphs = []
        current = None
        count = 0
        for line_index in range(mark.line + 1, end):
            line = view[line_index]
            if not line.strip():
                if current is not None:
                    paragraphs.append((*current, count))
                    current, count = None, 0
                continue
            start, stop = starts[line_index], starts[line_index] + len(line)
            first_line = line_index + 1 if current is None else current[2]
            current = (start if current is None else current[0], stop, first_line)
            count += sum(not character.isspace() for character in line)
        if current is not None:
            paragraphs.append((*current, count))
        if not paragraphs:
            return withhold("empty_marked_chapter")
        bodies.append(paragraphs)

    sizes = [sum(p[3] for p in body) for body in bodies]
    report.update(state="checked", chapter_count=len(marks), truncated=False)
    found = []
    for i, (mark, paragraphs, amount) in enumerate(zip(marks, bodies, sizes)):
        others = sizes[:i] + sizes[i+1:]
        typical = median(others)
        if amount < MIN_LONG_CHARS or amount * 2 < typical * 5 or len(paragraphs) < 6:
            continue
        if sum(typical / 2 <= size <= typical * 2 for size in others) < 2:
            continue
        hits = []
        prefix = 0
        for index, paragraph in enumerate(paragraphs, 1):
            prefix += paragraph[3]
            if index >= 3 and len(paragraphs) - index >= 3 and amount * 4 <= prefix * 10 <= amount * 6:
                hits.append((abs(amount - prefix * 2), index, prefix))
        if not hits:
            continue
        _, index, left = min(hits)
        prev, next_ = paragraphs[index - 1:index + 1]
        found.append({
            "code": "review_existing_break_in_long_chapter",
            "chapter_ordinal": i + 1,
            "printed_chapter_number": mark.number,
            "heading": {"line": mark.line + 1, "start": starts[mark.line], "end": starts[mark.line] + len(view[mark.line])},
            "body": {"start": paragraphs[0][0], "end": paragraphs[-1][1]},
            "existing_break": {"start": prev[1], "end": next_[0]},
            "next_paragraph": {"line": next_[2], "start": next_[0], "end": next_[1]},
            "rationale": {
                "chapter_nonspace_chars": amount,
                "other_chapters_median_nonspace_chars": typical,
                "left_nonspace_chars": left,
                "right_nonspace_chars": amount - left,
                "paragraphs_before": index,
                "paragraphs_after": len(paragraphs) - index,
            },
        })
    report["findings"] = found[:MAX_FINDINGS]
    report["truncated"] = len(found) > MAX_FINDINGS
    return report


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path, help="new local review JSON")
    args = parser.parse_args()
    try:
        report = chapter_balance(read_bounded(args.source, MAX_SOURCE))
        write_new(args.output, (json.dumps(report, ensure_ascii=False, indent=2) + "\n").encode("utf-8"))
    except (OSError, ValueError) as error:
        print(f"Chapter balance review refused: {error}", file=sys.stderr)
        return 1
    print("Wrote review-only evidence; ignore if the chapter length is intentional.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
