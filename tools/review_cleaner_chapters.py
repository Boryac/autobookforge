"""Review one to eight complete, explicitly selected chapters without writing drafts."""
from __future__ import annotations

import argparse
from hashlib import sha256
import json
from pathlib import Path
import sys

from editorial_proposal import read_bounded, write_new
from review_cleaner_fidelity import MAX_LINES as CHAPTER_MAX_LINES, MAX_SOURCE as CHAPTER_MAX_BYTES, evaluate
from review_cross_chapter_repetition import MAX_MANIFEST, confirmed_chapter_scope

BOOK_MAX_BYTES = 8 * 1024 * 1024
BOOK_MAX_LINES = 80_000
MAX_SELECTED = 8


def _digest(data: bytes) -> str:
    return sha256(data).hexdigest()


def _report_bytes(report: dict) -> bytes:
    return (json.dumps(report, ensure_ascii=True, indent=2) + "\n").encode("utf-8")


def inspect_selected_chapters(
    raw: bytes, scope_manifest: bytes, basename: str, selected: list[int], *,
    remove_ads: bool = False, normalize_spaces: bool = False, smart_linebreak: bool = False,
    paragraph_indent: bool = False,
) -> dict:
    if (type(selected) is not list or not 1 <= len(selected) <= MAX_SELECTED
            or any(type(ordinal) is not int or ordinal < 1 for ordinal in selected)
            or len(set(selected)) != len(selected)):
        raise ValueError("select one to eight distinct confirmed chapter ordinals")
    options = {"remove_ads": remove_ads, "normalize_spaces": normalize_spaces,
               "smart_linebreak": smart_linebreak, "paragraph_indent": paragraph_indent}
    if any(type(value) is not bool for value in options.values()):
        raise ValueError("cleaner options must be explicit booleans")
    scope = confirmed_chapter_scope(raw, scope_manifest, max_source=BOOK_MAX_BYTES, max_lines=BOOK_MAX_LINES)
    if max(selected) > len(scope.chapters):
        raise ValueError("selection refers to an unconfirmed chapter")

    sections = []
    for ordinal in sorted(selected):
        _, head, stop, _, _ = scope.chapters[ordinal - 1]
        byte_start = scope.byte_offsets[head]
        byte_end = scope.byte_offsets[stop] if stop < len(scope.lines) else len(raw)
        codepoint_end = scope.offsets[stop] if stop < len(scope.lines) else scope.codepoint_length
        section_raw = raw[byte_start:byte_end]
        line_count = section_raw.count(b"\n") + (not section_raw.endswith(b"\n"))
        entry = {
            "chapter_ordinal": ordinal, "source_sha256": _digest(section_raw),
            "source": {
                "first_line": head + 1, "end_line_exclusive": head + 1 + line_count,
                "start": scope.offsets[head], "end": codepoint_end,
                "byte_start": byte_start, "byte_end": byte_end,
                "size_bytes": len(section_raw), "physical_lines": line_count,
            },
        }
        if len(section_raw) > CHAPTER_MAX_BYTES:
            entry.update(state="held", reason="chapter_byte_budget")
        elif line_count > CHAPTER_MAX_LINES:
            entry.update(state="held", reason="chapter_line_budget")
        elif not any(scope.lines[line].strip() for line in range(head + 1, stop)):
            entry.update(state="held", reason="empty_chapter_body")
        elif any(head < line < stop for line in scope.authored_protected):
            entry.update(state="held", reason="authored_protected_ranges_not_supported_by_cleaner")
        else:
            try:
                report, draft = evaluate(section_raw, basename, **options)
            except ValueError:
                entry.update(state="held", reason="cleaner_comparison_budget_or_validation")
            else:
                candidate_digest = _digest(draft)
                if report["source_sha256"] != entry["source_sha256"] or report["draft_utf8_sha256"] != candidate_digest:
                    raise ValueError("chapter cleaner returned inconsistent source or candidate hashes")
                entry.update(
                    state="review_incomplete" if report["truncated"] else "reviewed",
                    draft_utf8_sha256=candidate_digest, fidelity_report_sha256=_digest(_report_bytes(report)),
                    fidelity_report=report,
                )
        sections.append(entry)
    held = sum(section["state"] == "held" for section in sections)
    incomplete = sum(section["state"] == "review_incomplete" for section in sections)
    return {
        "kind": "confirmed-chapter-cleaner-review-v1", "source_sha256": scope.source_sha256,
        "scope_sha256": _digest(scope_manifest), "confirmed_chapter_count": len(scope.chapters),
        "selected_chapters": sorted(selected), "whole_book_reviewed": False, "publication_approved": False,
        "composition_or_merge_performed": False, "candidate_files_written": False,
        "disposition": "selected_independent_chapter_review_only_no_approval_or_recombine",
        "source_basis": "utf8_input_after_optional_bom", "offset_unit": "unicode_code_point",
        "byte_offset_basis": "original_utf8_input_including_optional_bom",
        "chapter_alignment_offsets": "relative_to_each_chapter_slice",
        "aggregate_state": "selected_review_with_holds" if held or incomplete else "selected_review",
        "held_chapters": held, "incomplete_chapters": incomplete,
        "options": options, "chapters": sections,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("scope", type=Path)
    parser.add_argument("output", type=Path, help="fresh chapter evidence JSON, not draft text")
    parser.add_argument("--chapter", type=int, action="append", required=True, help="one confirmed chapter ordinal")
    parser.add_argument("--profile", required=True, choices=("no-ad-rules", "with-ad-rules"))
    parser.add_argument("--normalize-spaces", action="store_true")
    parser.add_argument("--smart-linebreak", action="store_true")
    parser.add_argument("--paragraph-indent", action="store_true")
    args = parser.parse_args()
    try:
        if (args.source.suffix.lower() != ".txt" or args.scope.suffix.lower() != ".json"
                or args.output.suffix.lower() != ".json"):
            raise ValueError("choose explicit TXT source, JSON scope and a new JSON report")
        evidence = inspect_selected_chapters(
            read_bounded(args.source, BOOK_MAX_BYTES), read_bounded(args.scope, MAX_MANIFEST),
            args.source.name, args.chapter, remove_ads=args.profile == "with-ad-rules",
            normalize_spaces=args.normalize_spaces, smart_linebreak=args.smart_linebreak,
            paragraph_indent=args.paragraph_indent,
        )
        write_new(args.output, _report_bytes(evidence))
    except (ValueError, OSError, RecursionError) as error:
        print(f"Selected chapter review refused: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
