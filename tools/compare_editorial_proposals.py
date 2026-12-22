"""Compare independently pinned editorial proposals without applying any edit."""
from __future__ import annotations

import argparse
from hashlib import sha256
import json
from pathlib import Path
import re

from check_publisher_asset import unique_fields
from editorial_proposal import MAX_PROPOSAL, MAX_SOURCE, approve, read_bounded
from plan_batch_retry import ordinary_directory

SCHEMA = "autobookforge.parallel-editorial-proposal-review.v1"
_SHA = re.compile(r"[0-9a-f]{64}\Z")


def _exact_read(path: Path, expected: str, suffix: str, limit: int) -> bytes:
    if not isinstance(expected, str) or not _SHA.fullmatch(expected):
        raise ValueError("Expected a lowercase exact source or proposal SHA-256.")
    path = path.absolute()
    if path.suffix.lower() != suffix:
        raise ValueError("Choose explicit local TXT and proposal JSON files.")
    ordinary_directory(path.parent)
    raw = read_bounded(path, limit)
    if not raw or sha256(raw).hexdigest() != expected:
        raise ValueError("Source or proposal bytes no longer match the declared SHA-256.")
    return raw


def _positions(source: bytes, selected: set[int]) -> dict[int, dict]:
    # The standard proposal numbers nonblank physical LF/CRLF rows.
    # Preserve raw file byte coordinates, including any transport BOM.
    offset = 3 if source.startswith(b"\xef\xbb\xbf") else 0
    paragraph = line = 0
    result = {}
    while offset < len(source):
        line += 1
        newline = source.find(b"\n", offset)
        stop = len(source) if newline < 0 else newline
        end = stop - 1 if source[stop - 1:stop] == b"\r" else stop
        if source[offset:end].decode("utf-8").strip(" \t\u3000"):
            paragraph += 1
            if paragraph in selected:
                result[paragraph] = {"line": line, "byte_start": offset, "byte_end": end}
                if len(result) == len(selected):
                    return result
        offset = stop + 1
    raise ValueError("Could not bind proposal paragraph locations to the exact source.")


def compare(source_path: Path, source_sha256: str, proposals: list[tuple[Path, str]]) -> dict:
    if not 2 <= len(proposals) <= 8:
        raise ValueError("Choose two to eight exact proposal files.")
    if not all(isinstance(pin, str) and _SHA.fullmatch(pin) for _, pin in proposals):
        raise ValueError("Expected a lowercase exact proposal SHA-256.")
    if len({pin for _, pin in proposals}) != len(proposals):
        raise ValueError("A repeated proposal digest is not an independent input.")

    source = _exact_read(source_path, source_sha256, ".txt", MAX_SOURCE)
    positions, stamps = {}, []
    for ordinal, (path, expected) in enumerate(proposals, 1):
        raw = _exact_read(path, expected, ".json", MAX_PROPOSAL)
        # Rebuild the canonical proposal against these exact source bytes.
        # The helper returns a candidate in memory; never store or write it.
        approve(source, raw)
        proposal = json.loads(raw.decode("utf-8"), object_pairs_hook=unique_fields)
        count = 0
        for row in proposal["selection"]:
            if row["before"] != row["after"]:
                positions.setdefault(row["paragraph"], {}).setdefault(row["after"], []).append(ordinal)
                count += 1
        stamps.append({"input_ordinal": ordinal, "sha256": expected, "changed_paragraphs": count})
    if not 1 <= len(positions) <= 128:
        raise ValueError("The comparison does not fit its complete paragraph budget.")
    locators = _positions(source, set(positions))
    groups = []
    counts = {"single_proposal": 0, "same_exact_candidate": 0, "conflicting_candidates": 0}
    for paragraph, alternatives in sorted(positions.items()):
        aligned = list(alternatives.values())
        status = ("conflicting_candidates" if len(aligned) > 1 else
                  "same_exact_candidate" if len(aligned[0]) > 1 else "single_proposal")
        counts[status] += 1
        groups.append({"paragraph": paragraph, **locators[paragraph], "status": status,
                       "alternative_input_ordinals": aligned})
    return {"schema": SCHEMA, "state": "hold_conflicting_candidates" if counts["conflicting_candidates"] else "reported_only",
            "source_sha256": source_sha256, "offset_unit": "raw_utf8_bytes", "proposals": stamps,
            "counts": counts, "paragraphs": groups, "reviewer_identity_verified": False,
            "author_approval_verified": False, "publication_approved": False, "source_edited": False}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--source-sha256", required=True)
    parser.add_argument("--proposal", action="append", nargs=2, metavar=("JSON", "SHA256"), required=True)
    args = parser.parse_args()
    try:
        result = compare(args.source, args.source_sha256, [(Path(name), pin) for name, pin in args.proposal])
    except (ValueError, OSError, RecursionError):
        parser.exit(1, "Proposal comparison refused: invalid, stale, duplicate, or out-of-scope local evidence.\n")
    print(json.dumps(result, ensure_ascii=True, indent=2))
    return 2 if result["state"] == "hold_conflicting_candidates" else 0


if __name__ == "__main__":
    raise SystemExit(main())
