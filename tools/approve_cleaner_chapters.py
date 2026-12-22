"""Write a new, partially cleaned manuscript from individually accepted chapter candidates."""
from __future__ import annotations

import argparse
from hashlib import sha256
import json
from pathlib import Path
import sys

from approve_cleaner_draft import SCHEMA as DRAFT_DECISION_SCHEMA, validate as validate_fidelity_draft
from check_publisher_asset import unique_fields
from editorial_proposal import read_bounded, write_new
from review_cleaner_chapters import BOOK_MAX_BYTES, BOOK_MAX_LINES, CHAPTER_MAX_BYTES, CHAPTER_MAX_LINES, MAX_SELECTED
from review_cross_chapter_repetition import MAX_MANIFEST, confirmed_chapter_scope

SCHEMA = "autobookforge.partial-cleaner-chapter-decision.v1"
MAX_REPORT_BYTES = 512 * 1024
MAX_DECISION_BYTES = 16 * 1024
MAX_CANDIDATE_BYTES = 16 * 1024 * 1024
_ACCEPTANCE_FIELDS = {"chapter_ordinal", "decision", "source_sha256", "fidelity_report_sha256", "draft_utf8_sha256"}


def _sha(data: bytes) -> str:
    return sha256(data).hexdigest()


def _review_bytes(report: dict) -> bytes:
    return (json.dumps(report, ensure_ascii=True, indent=2) + "\n").encode("utf-8")


def _json(raw: bytes, maximum: int, name: str) -> dict:
    if type(raw) is not bytes or not 0 < len(raw) <= maximum:
        raise ValueError(f"{name} exceeds its byte limit")
    value = json.loads(raw.decode("utf-8"), object_pairs_hook=unique_fields)
    if type(value) is not dict:
        raise ValueError(f"{name} must be a JSON object")
    return value


def _body_window(chapter: bytes) -> tuple[bytes, int, int]:
    """Locate body text without including either original boundary separator."""
    head_stop = chapter.find(b"\n")
    if head_stop < 0:
        raise ValueError("chapter candidate has no body after its exact heading")
    heading = chapter[:head_stop].removesuffix(b"\r")
    cursor, first, last = head_stop + 1, None, None
    while cursor < len(chapter):
        stop = chapter.find(b"\n", cursor)
        next_cursor = len(chapter) if stop == -1 else stop + 1
        row_end = len(chapter) if stop == -1 else stop
        row = chapter[cursor:row_end].removesuffix(b"\r")
        if row.decode("utf-8").strip():
            if first is None:
                first = cursor
            last = cursor + len(row)
        cursor = next_cursor
    if first is None or last is None:
        raise ValueError("chapter candidate has no nonblank body after its exact heading")
    return heading, first, last


def approve_partial_chapters(
    raw: bytes, scope_raw: bytes, report_raw: bytes, decision_raw: bytes, basename: str,
) -> tuple[bytes, dict]:
    review = _json(report_raw, MAX_REPORT_BYTES, "selected chapter report")
    decision = _json(decision_raw, MAX_DECISION_BYTES, "individual chapter decision")
    scope = confirmed_chapter_scope(raw, scope_raw, max_source=BOOK_MAX_BYTES, max_lines=BOOK_MAX_LINES)
    scope_pin, review_pin = _sha(scope_raw), _sha(report_raw)
    if (decision.keys() != {"schema", "source_sha256", "scope_sha256", "report_sha256", "chapters"}
            or decision["schema"] != SCHEMA or decision["source_sha256"] != scope.source_sha256
            or decision["scope_sha256"] != scope_pin or decision["report_sha256"] != review_pin):
        raise ValueError("individual decision must bind the exact original source, scope and selected report")
    if (review.get("kind") != "confirmed-chapter-cleaner-review-v1"
            or review.get("source_sha256") != scope.source_sha256 or review.get("scope_sha256") != scope_pin
            or review.get("confirmed_chapter_count") != len(scope.chapters)
            or review.get("whole_book_reviewed") is not False or review.get("publication_approved") is not False
            or review.get("composition_or_merge_performed") is not False):
        raise ValueError("report is not the exact selected-only chapter review for this source")
    reviewed_rows = review.get("chapters")
    if type(reviewed_rows) is not list or not 1 <= len(reviewed_rows) <= MAX_SELECTED:
        raise ValueError("selected chapter report rows are invalid")
    reviewed = {}
    for row in reviewed_rows:
        ordinal = row.get("chapter_ordinal") if type(row) is dict else None
        if type(ordinal) is not int or ordinal in reviewed or not 1 <= ordinal <= len(scope.chapters):
            raise ValueError("selected chapter report rows are not unique confirmed ordinals")
        reviewed[ordinal] = row
    if review.get("selected_chapters") != sorted(reviewed):
        raise ValueError("report chapter selection does not match its reviewed rows")
    accepted_rows = decision["chapters"]
    if type(accepted_rows) is not list or not 1 <= len(accepted_rows) <= MAX_SELECTED:
        raise ValueError("accept one to eight chapters individually")
    accepted = {}
    for row in accepted_rows:
        if type(row) is not dict or row.keys() != _ACCEPTANCE_FIELDS or row["decision"] != "accept":
            raise ValueError("each chapter must carry explicit individual acceptance and exact hashes")
        ordinal = row["chapter_ordinal"]
        if type(ordinal) is not int or ordinal in accepted or ordinal not in reviewed:
            raise ValueError("every individually accepted chapter must be uniquely present in the report")
        accepted[ordinal] = row

    edits = []
    for ordinal, acceptance in sorted(accepted.items()):
        prior = reviewed[ordinal]
        fidelity = prior.get("fidelity_report")
        if prior.get("state") != "reviewed" or type(fidelity) is not dict or fidelity.get("truncated") is not False:
            raise ValueError(f"chapter {ordinal} is held or its comparison is incomplete")
        if fidelity.get("options") != review.get("options"):
            raise ValueError(f"chapter {ordinal} cleaner options differ from its selected report")
        _, head, stop, _, _ = scope.chapters[ordinal - 1]
        start = scope.byte_offsets[head]
        end = scope.byte_offsets[stop] if stop < len(scope.lines) else len(raw)
        chapter_raw = raw[start:end]
        line_count = chapter_raw.count(b"\n") + (not chapter_raw.endswith(b"\n"))
        if (len(chapter_raw) > CHAPTER_MAX_BYTES or line_count > CHAPTER_MAX_LINES
                or any(head < line < stop for line in scope.authored_protected)):
            raise ValueError(f"chapter {ordinal} requires an individual manual review")
        expected = {
            "first_line": head + 1, "end_line_exclusive": head + 1 + line_count,
            "start": scope.offsets[head], "end": scope.offsets[stop] if stop < len(scope.lines) else scope.codepoint_length,
            "byte_start": start, "byte_end": end, "size_bytes": len(chapter_raw), "physical_lines": line_count,
        }
        if prior.get("source") != expected:
            raise ValueError(f"chapter {ordinal} source interval is stale")
        nested_report = _review_bytes(fidelity)
        for key, value in (
            ("source_sha256", _sha(chapter_raw)),
            ("fidelity_report_sha256", _sha(nested_report)),
            ("draft_utf8_sha256", fidelity.get("draft_utf8_sha256")),
        ):
            if value is None or prior.get(key) != value or acceptance[key] != value:
                raise ValueError(f"chapter {ordinal} candidate or report hash is stale")
        inner_decision = {
            "schema": DRAFT_DECISION_SCHEMA, "decision": "accept",
            "source_sha256": acceptance["source_sha256"], "report_sha256": acceptance["fidelity_report_sha256"],
            "draft_utf8_sha256": acceptance["draft_utf8_sha256"],
        }
        draft = validate_fidelity_draft(chapter_raw, basename, nested_report, _review_bytes(inner_decision))
        original_heading, old_start, old_end = _body_window(chapter_raw)
        candidate_heading, new_start, new_end = _body_window(draft)
        if original_heading != candidate_heading:
            raise ValueError(f"chapter {ordinal} candidate changes the exact chapter heading")
        body = draft[new_start:new_end]
        if body == chapter_raw[old_start:old_end]:
            raise ValueError(f"chapter {ordinal} has no body change after preserving original boundaries")
        edits.append((start + old_start, start + old_end, body, {
            "chapter_ordinal": ordinal, "source_sha256": acceptance["source_sha256"],
            "fidelity_report_sha256": acceptance["fidelity_report_sha256"],
            "accepted_draft_utf8_sha256": acceptance["draft_utf8_sha256"],
            "inserted_body_sha256": _sha(body), "original_byte_start": start + old_start,
            "original_byte_end": start + old_end,
        }))

    if len(raw) + sum(len(body) - (end - start) for start, end, body, _ in edits) > MAX_CANDIDATE_BYTES:
        raise ValueError("partial candidate exceeds its output size limit")
    pieces, cursor = [], 0
    for start, end, body, _ in edits:
        if not cursor <= start < end <= len(raw):
            raise ValueError("accepted chapter bodies overlap or no longer match source bounds")
        pieces.extend((raw[cursor:start], body))
        cursor = end
    pieces.append(raw[cursor:])
    candidate = b"".join(pieces)
    return candidate, {
        "kind": "partial-cleaner-candidate-receipt-v1", "source_sha256": scope.source_sha256,
        "scope_sha256": scope_pin, "selected_report_sha256": review_pin, "decision_sha256": _sha(decision_raw),
        "output_sha256": _sha(candidate), "changed_chapters": [entry for _, _, _, entry in edits],
        "whole_book_cleaned": False, "publication_approved": False,
        "disposition": "partial_candidate_accepted_chapter_bodies_only",
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("scope", type=Path)
    parser.add_argument("report", type=Path)
    parser.add_argument("decision", type=Path)
    parser.add_argument("output", type=Path, help="new partial TXT candidate, never the source")
    args = parser.parse_args()
    try:
        if (args.source.suffix.lower() != ".txt" or args.output.suffix.lower() != ".txt"
                or any(path.suffix.lower() != ".json" for path in (args.scope, args.report, args.decision))):
            raise ValueError("choose TXT source and new TXT output with JSON scope, report and decision")
        data, receipt = approve_partial_chapters(
            read_bounded(args.source, BOOK_MAX_BYTES), read_bounded(args.scope, MAX_MANIFEST),
            read_bounded(args.report, MAX_REPORT_BYTES), read_bounded(args.decision, MAX_DECISION_BYTES), args.source.name,
        )
        write_new(args.output, data)
        print(json.dumps(receipt, ensure_ascii=True))
    except (ValueError, OSError, RecursionError) as error:
        print(f"Partial cleaner candidate refused: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
