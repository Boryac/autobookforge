"""Convert explicitly selected, source-bound model notes into an editorial preview."""
from __future__ import annotations

import argparse
import codecs
from hashlib import sha256
from io import StringIO
from itertools import islice
import json
from pathlib import Path
import re
import sys

from autobookforge.core.boilerplate import AdConfig, URL_RE, fenced_code_rows, is_protected_watermark_line
from autobookforge.llm.tasks.proofread import _local_literal
from editorial_proposal import MAX_PROPOSAL, MAX_SOURCE, encode_proposal, make_proposal, read_bounded, write_new


SCHEMA = "autobookforge.model-proofread-review.v1"
MAX_REVIEW = 32 * 1024
MAX_SUGGESTIONS = 32
_PROTECTED_MARKUP = re.compile(r"^ {0,3}(?:#{1,6}(?:[ \t]|$)|>)|^\s*引用\s*[：:]")


def unique_fields(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate model review field")
        result[key] = value
    return result


def _checked_review(source: bytes, review: bytes) -> tuple[dict, list[dict]]:
    if not isinstance(source, bytes) or len(source) > MAX_SOURCE or len(review) > MAX_REVIEW:
        raise ValueError("source or review exceeds the supported size")
    if b"\x00" in source or b"\r" in source.replace(b"\r\n", b""):
        raise ValueError("source must be bounded UTF-8 plain text with LF or CRLF")
    result = json.loads(review.decode("utf-8"), object_pairs_hook=unique_fields)
    if not isinstance(result, dict) or result.keys() != {"schema", "source_sha256", "suggestions"} or result["schema"] != SCHEMA:
        raise ValueError("expected a normalized model proofreading review")
    if result["source_sha256"] != sha256(source).hexdigest():
        raise ValueError("review does not refer to the exact manuscript bytes")
    rows = result["suggestions"]
    if not isinstance(rows, list) or not 1 <= len(rows) <= MAX_SUGGESTIONS:
        raise ValueError("review must contain 1–32 suggestions")

    by_id = {}
    by_paragraph: dict[int, list[int]] = {}
    for row in rows:
        if not isinstance(row, dict) or row.keys() != {"id", "paragraph", "original", "replacement"}:
            raise ValueError("each suggestion must contain exactly id, paragraph, original and replacement")
        identifier, paragraph = row["id"], row["paragraph"]
        if (type(identifier) is not int or not 1 <= identifier <= 65535 or identifier in by_id
                or type(paragraph) is not int or paragraph < 1):
            raise ValueError("suggestion ID must be a unique positive integer and its paragraph must be positive")
        original, replacement = row["original"], row["replacement"]
        if not _local_literal(original) or not _local_literal(replacement) or original == replacement:
            raise ValueError("review requires distinct, visible single-line literals up to 40 code points")
        by_id[identifier] = row
        by_paragraph.setdefault(paragraph, []).append(identifier)

    text = source.decode("utf-8-sig")
    byte_offset = len(codecs.BOM_UTF8) if source.startswith(codecs.BOM_UTF8) else 0
    config = AdConfig()
    paragraph = 0
    pending = set(by_paragraph)
    locations = []
    target_rows = set()
    for physical, line in enumerate(StringIO(text, newline="\n")):
        line_start = byte_offset
        byte_offset += len(line.encode("utf-8"))
        body = line.removesuffix("\n").removesuffix("\r")
        if not body.strip(" \t\u3000"):
            continue
        paragraph += 1
        if paragraph not in pending:
            continue
        if len(body.encode("utf-8")) > 1024:
            raise ValueError(f"paragraph {paragraph} exceeds the editorial preview limit")
        if (is_protected_watermark_line(body, config) or URL_RE.search(body) or _PROTECTED_MARKUP.match(body)):
            raise ValueError(f"paragraph {paragraph} is protected and requires direct author review")
        target_rows.add(physical)
        for identifier in by_paragraph[paragraph]:
            original = by_id[identifier]["original"]
            at = body.find(original)
            if at < 0 or body.find(original, at + 1) != -1:
                raise ValueError(f"reviewed literal must occur exactly once in paragraph {paragraph}")
            start = line_start + len(body[:at].encode("utf-8"))
            locations.append({
                "id": identifier, "paragraph": paragraph, "physical_line": physical + 1,
                "start_byte": start, "end_byte": start + len(original.encode("utf-8")),
            })
        pending.remove(paragraph)
        if not pending:
            break
    if pending:
        raise ValueError("review references a missing paragraph")
    # Only scan as far as the last claimed source row; avoid storing all
    # protected indices in a manuscript that consists mainly of literal text.
    fenced = fenced_code_rows(islice(StringIO(text, newline="\n"), max(target_rows) + 1))
    if any(physical in target_rows for physical in fenced):
        raise ValueError("review references protected code, math or inline literals")
    return by_id, sorted(locations, key=lambda location: (location["start_byte"], location["id"]))


def checked_rows(source: bytes, review: bytes) -> dict:
    """Validate every suggestion and return its original review row by ID."""
    rows, _ = _checked_review(source, review)
    return rows


def _pin_review(review: bytes, expected_sha256: str) -> None:
    if len(review) > MAX_REVIEW or expected_sha256 != sha256(review).hexdigest():
        raise ValueError("selection must pin the exact bounded review bytes")


def inspect_review(source: bytes, review: bytes, review_sha256: str) -> dict:
    _pin_review(review, review_sha256)
    _, locations = _checked_review(source, review)
    return {
        "schema": "autobookforge.model-proofread-locator-audit.v1",
        "state": "review_only_no_edits",
        "source_sha256": sha256(source).hexdigest(),
        "review_sha256": review_sha256,
        "offset_unit": "original_utf8_bytes",
        "locations": locations,
    }


def propose(source: bytes, review: bytes, review_sha256: str, selected: list[int]) -> bytes:
    _pin_review(review, review_sha256)
    if not isinstance(selected, list) or not 1 <= len(selected) <= 8 or any(type(item) is not int for item in selected):
        raise ValueError("select 1–8 reviewed integer IDs")
    rows, _ = _checked_review(source, review)
    if len(set(selected)) != len(selected) or any(item not in rows for item in selected):
        raise ValueError("selection contains duplicate or unknown IDs")
    edits = [{key: value for key, value in rows[item].items() if key != "id"} for item in selected]
    preview, _ = make_proposal(source, edits=edits)
    encoded = encode_proposal(preview)
    if len(encoded) > MAX_PROPOSAL:
        raise ValueError("editorial proposal exceeds the supported size")
    return encoded


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("review", type=Path)
    parser.add_argument("proposal", type=Path, help="new JSON proposal or locator audit; not a revised manuscript")
    parser.add_argument("--review-sha256", required=True, help="exact SHA-256 of the reviewed JSON bytes")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--select", type=int, nargs="+", help="1–8 individually chosen suggestion IDs")
    mode.add_argument("--inspect", action="store_true", help="exact source locators only; no proposal")
    args = parser.parse_args()
    try:
        if args.proposal.suffix.lower() != ".json":
            raise ValueError("choose a new JSON proposal path")
        source = read_bounded(args.source, MAX_SOURCE)
        review = read_bounded(args.review, MAX_REVIEW)
        if args.inspect:
            audit = inspect_review(source, review, args.review_sha256)
            output = (json.dumps(audit, sort_keys=True, indent=2) + "\n").encode("utf-8")
        else:
            output = propose(source, review, args.review_sha256, args.select)
        write_new(args.proposal, output)
    except (OSError, ValueError, RecursionError) as error:
        print(f"Model proofreading handoff refused: {error}", file=sys.stderr)
        return 1
    print("Wrote local source locators only. Manuscript unchanged." if args.inspect else
          "Wrote a new editorial preview; review and approve separately. Manuscript unchanged.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
