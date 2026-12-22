"""Compare one raw UTF-8 manuscript with a deterministic in-memory cleaner draft."""
import argparse
from difflib import SequenceMatcher
from hashlib import sha256
import json
from pathlib import Path
import re
import sys

from autobookforge.core.cleaner import prepare
from editorial_proposal import read_bounded, write_new

MAX_SOURCE = 512 * 1024
MAX_LINES = 2400
MAX_GROUPS = 64
LINE_BREAK = re.compile(r"\r\n|\r|\n")


def line_view(text):
    rows, positions = [], []
    cursor = 0
    for found in LINE_BREAK.finditer(text):
        if len(rows) >= MAX_LINES:
            raise ValueError("physical line budget exhausted; no partial comparison")
        positions.append((cursor, found.start()))
        rows.append(text[cursor:found.start()])
        cursor = found.end()
    if cursor < len(text):
        if len(rows) >= MAX_LINES:
            raise ValueError("physical line budget exhausted; no partial comparison")
        positions.append((cursor, len(text)))
        rows.append(text[cursor:])
    return rows, positions


def span(positions, first, stop, text_length):
    start = positions[first][0] if first < len(positions) else text_length
    end = positions[stop - 1][1] if first < stop else start
    return {"first_line": first + 1, "end_line_exclusive": stop + 1, "start": start, "end": end}


def evaluate(raw, filename, *, remove_ads=False, normalize_spaces=False, smart_linebreak=False, paragraph_indent=False):
    if not raw or len(raw) > MAX_SOURCE or b"\x00" in raw:
        raise ValueError("choose a nonempty UTF-8 TXT of at most 512 KiB")
    source = raw.decode("utf-8-sig")
    original, before_offsets = line_view(source)
    options = {
        "remove_ads": remove_ads, "normalize_spaces": normalize_spaces,
        "smart_linebreak": smart_linebreak, "paragraph_indent": paragraph_indent,
    }
    draft = prepare(source, filename=filename, **options)
    draft_bytes = draft.text.encode('utf-8')
    after, after_offsets = line_view(draft.text)
    groups = []
    tallies = {"equal_source_lines": 0, "source_lines_in_changed_spans": 0, "draft_lines_in_changed_spans": 0}
    number = 0
    # Repeated lines have no uniquely attributable identity; these are aligned
    # regions of two exact text states, not a cleaner trace or reasons for edits.
    for op, i, j, a, b in SequenceMatcher(None, original, after, autojunk=False).get_opcodes():
        if op == "equal":
            tallies["equal_source_lines"] += j - i
            continue
        number += 1
        tallies["source_lines_in_changed_spans"] += j - i
        tallies["draft_lines_in_changed_spans"] += b - a
        if len(groups) < MAX_GROUPS:
            groups.append({
                "alignment": op, "source": span(before_offsets, i, j, len(source)),
                "draft": span(after_offsets, a, b, len(draft.text)),
            })
    return {
        "kind": "cleaner-fidelity-review-v1",
        "source_sha256": sha256(raw).hexdigest(),
        "source_basename_sha256": sha256(filename.encode("utf-8")).hexdigest(),
        "draft_utf8_sha256": sha256(draft_bytes).hexdigest(),
        "disposition": "human_review_required_no_source_changes_or_approved_deletions",
        "source_basis": "utf8_input_after_optional_bom",
        "offset_unit": "unicode_code_point",
        "options": options, "production_cleaner_stats": draft.stats.as_dict(),
        "newline_evidence": {
            "source_crlf": source.count("\r\n"),
            "source_lone_cr": source.count("\r") - source.count("\r\n"),
            "source_ends_with_line_break": source.endswith(("\r", "\n")),
            "draft_ends_with_line_break": draft.text.endswith("\n"),
        },
        "changed_span_count": number, "truncated": number > MAX_GROUPS,
        "line_tallies": tallies, "changed_spans": groups,
    }, draft_bytes

def inspect(raw, filename, *, remove_ads=False, normalize_spaces=False, smart_linebreak=False, paragraph_indent=False):
    report, _ = evaluate(raw, filename, remove_ads=remove_ads, normalize_spaces=normalize_spaces,
                         smart_linebreak=smart_linebreak, paragraph_indent=paragraph_indent)
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--profile", required=True, choices=("no-ad-rules", "with-ad-rules"))
    parser.add_argument("--normalize-spaces", action="store_true")
    parser.add_argument("--smart-linebreak", action="store_true")
    parser.add_argument("--paragraph-indent", action="store_true")
    args = parser.parse_args()
    try:
        if args.source.suffix.lower() != ".txt" or args.output.suffix.lower() != ".json":
            raise ValueError("choose explicit TXT input and a new JSON report")
        result = inspect(
            read_bounded(args.source, MAX_SOURCE), args.source.name, remove_ads=args.profile == "with-ad-rules",
            normalize_spaces=args.normalize_spaces, smart_linebreak=args.smart_linebreak,
            paragraph_indent=args.paragraph_indent,
        )
        write_new(args.output, (json.dumps(result, ensure_ascii=True, indent=2) + "\n").encode())
    except (ValueError, OSError) as exc:
        print(f"Cleaner fidelity review refused: {exc}", file=sys.stderr)
        return 1
    print("Wrote review-only text differences without changing the manuscript or writing a draft.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
