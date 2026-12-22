"""Review unusually dense complete TXT blocks in an explicitly selected body range."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import sys

from editorial_proposal import MAX_SOURCE, read_bounded, write_new

MAX_LINES = 20_000
MAX_LOCATIONS = 12
MIN_THRESHOLD = 100
MAX_THRESHOLD = 50_000


def inspect(raw, expected_sha256, *, first_line, last_line, review_at):
    if not raw or len(raw) > MAX_SOURCE or b"\x00" in raw or b"\r" in raw.replace(b"\r\n", b""):
        raise ValueError("requires nonempty bounded UTF-8 TXT with LF or CRLF")
    pin = sha256(raw).hexdigest()
    if expected_sha256 != pin:
        raise ValueError("source digest does not match the selected snapshot")
    if type(review_at) is not int or not MIN_THRESHOLD <= review_at <= MAX_THRESHOLD:
        raise ValueError("select an explicit threshold from 100 to 50000 non-whitespace code points")
    source = raw.decode("utf-8-sig")
    if source.count("\n") >= MAX_LINES:
        raise ValueError("source exceeds the line budget")
    lines, offsets = [], []
    offset = 0
    for physical in source.split("\n"):
        lines.append(physical.removesuffix("\r"))
        offsets.append(offset)
        offset += len(physical) + 1
    if (type(first_line) is not int or type(last_line) is not int
        or not 1 <= first_line <= last_line <= len(lines)
        or not lines[first_line-1].strip() or not lines[last_line-1].strip()
        or (first_line > 1 and lines[first_line-2].strip())
        or (last_line < len(lines) and lines[last_line].strip())):
        raise ValueError("select the first and last nonempty lines of complete blank-delimited body blocks")

    findings, examined, findings_total = [], 0, 0
    cursor = first_line - 1
    while cursor < last_line:
        if not lines[cursor].strip():
            cursor += 1
            continue
        begin, count = cursor, 0
        while cursor < last_line and lines[cursor].strip():
            count += sum(not character.isspace() for character in lines[cursor])
            cursor += 1
        examined += 1
        if count >= review_at:
            findings_total += 1
            if len(findings) < MAX_LOCATIONS:
                findings.append({
                    "code": "review_dense_body_block",
                    "span": {"first_line": begin+1, "last_line": cursor,
                             "start": offsets[begin], "end": offsets[cursor-1]+len(lines[cursor-1])},
                    "nonspace_code_points": count,
                })
    return {
        "kind": "dense-body-block-review-v1", "source_sha256": pin,
        "source_basis": "utf8_input_after_optional_bom", "offset_unit": "unicode_code_point",
        "scope": {"first_line": first_line, "last_line": last_line},
        "disposition": "review_only_may_be_intentional_no_splits_proposed",
        "state": "checked", "review_at_nonspace_code_points": review_at,
        "blocks_examined": examined, "findings_total": findings_total,
        "locations_truncated": findings_total > len(findings), "findings": findings,
    }


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("source", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--sha256", required=True)
    cli.add_argument("--first-line", required=True, type=int)
    cli.add_argument("--last-line", required=True, type=int)
    cli.add_argument("--review-at", required=True, type=int)
    args = cli.parse_args()
    try:
        if args.source.suffix.lower() != ".txt" or args.output.suffix.lower() != ".json":
            raise ValueError("select a TXT source and fresh JSON report")
        report = inspect(read_bounded(args.source, MAX_SOURCE), args.sha256, first_line=args.first_line,
                         last_line=args.last_line, review_at=args.review_at)
        write_new(args.output, (json.dumps(report, indent=2) + "\n").encode("utf-8"))
    except (OSError, ValueError):
        print("Dense block review refused: check the local source pin, complete scope, threshold and fresh output.", file=sys.stderr)
        return 1
    print("Wrote local review-only locations. No breaks were inserted.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
