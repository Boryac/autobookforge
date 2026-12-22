"""Convert explicitly selected terminology findings into a fresh approval proposal."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import sys

from editorial_proposal import MAX_PROPOSAL, MAX_SOURCE, encode_proposal, make_proposal, read_bounded, write_new
from review_glossary_variants import MAX_LEXICON, review


MAX_REPORT = 256 * 1024
MAX_SELECTION = 4 * 1024


def read_selection(raw: bytes) -> dict:
    if len(raw) > MAX_SELECTION:
        raise ValueError("selection exceeds 4 KiB")

    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("duplicate selection field")
            fields[key] = value
        return fields

    data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    if not isinstance(data, dict) or data.keys() != {"review_sha256", "positions"}:
        raise ValueError("selection needs exactly review_sha256 and positions")
    return data


def propose(source: bytes, lexicon: bytes, report: bytes, selection: bytes) -> bytes:
    if len(report) > MAX_REPORT:
        raise ValueError("review report exceeds 256 KiB")
    selected = read_selection(selection)
    if selected["review_sha256"] != hashlib.sha256(report).hexdigest():
        raise ValueError("selection does not refer to this exact review report")
    verified = review(source, lexicon)
    canonical = (json.dumps(verified, ensure_ascii=False, indent=2) + "\n").encode("utf-8")
    if report != canonical:
        raise ValueError("review report differs from the current manuscript and lexicon")

    choices = selected["positions"]
    if not isinstance(choices, list) or not 1 <= len(choices) <= 8:
        raise ValueError("select 1–8 explicit reported positions")
    available = {
        (spot["start"], spot["end"]): (row["variant"], row["preferred"])
        for row in verified["matches"] for spot in row["occurrences"]
    }
    spans = []
    for choice in choices:
        if not isinstance(choice, dict) or choice.keys() != {"start", "end"}:
            raise ValueError("each selected position requires exactly start and end")
        start, end = choice["start"], choice["end"]
        if type(start) is not int or type(end) is not int or (start, end) not in available:
            raise ValueError("selected position is not a displayed finding")
        spans.append((start, end))
    spans.sort()
    if any(start < previous[1] for previous, (start, _) in zip(spans, spans[1:])):
        raise ValueError("selected positions must not overlap or repeat")

    offset = paragraph = cursor = 0
    edits = []
    used = set()
    for line in source.decode("utf-8-sig").split("\n"):
        body = line.removesuffix("\r")
        if body.strip(" \t\u3000"):
            paragraph += 1
            while cursor < len(spans) and spans[cursor][0] < offset + len(body):
                start, end = spans[cursor]
                variant, preferred = available[(start, end)]
                if start < offset or end > offset + len(body) or body[start-offset:end-offset] != variant:
                    raise ValueError("finding does not match this paragraph")
                if paragraph in used:
                    raise ValueError("select at most one position per paragraph")
                used.add(paragraph)
                edits.append({"paragraph": paragraph, "original": variant, "replacement": preferred})
                cursor += 1
        if cursor == len(spans):
            break
        offset += len(line) + 1
    if len(edits) != len(spans):
        raise ValueError("selected findings could not be resolved to complete paragraphs")

    planned, _ = make_proposal(source, edits=edits)
    output = encode_proposal(planned)
    if len(output) > MAX_PROPOSAL:
        raise ValueError("proposal exceeds the supported size")
    return output


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("lexicon", type=Path)
    parser.add_argument("review_report", type=Path)
    parser.add_argument("selection", type=Path, help="exact review digest and manually selected positions")
    parser.add_argument("proposal", type=Path, help="new local proposal, not a revised manuscript")
    args = parser.parse_args()
    try:
        proposed = propose(
            read_bounded(args.source, MAX_SOURCE),
            read_bounded(args.lexicon, MAX_LEXICON),
            read_bounded(args.review_report, MAX_REPORT),
            read_bounded(args.selection, MAX_SELECTION),
        )
        write_new(args.proposal, proposed)
    except (OSError, ValueError, RecursionError) as error:
        print(f"Terminology proposal refused: {error}", file=sys.stderr)
        return 1
    print("Wrote a new proposal for explicit approval; manuscript unchanged.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
