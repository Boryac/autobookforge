"""Review explicitly authored event, date label and character references in local TXT."""
from __future__ import annotations

import argparse
from datetime import date
import hashlib
import json
from pathlib import Path
import re
import sys

from editorial_proposal import MAX_SOURCE, read_bounded, write_new


MAX_MANIFEST = 32 * 1024
MAX_EVENTS = 32
MAX_LINES = 20_000
IDENT = re.compile(r"[a-z][a-z0-9_-]{0,39}\Z")
ISO_LABEL = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}\Z")


def load_manifest(raw: bytes) -> dict[int, dict]:
    if len(raw) > MAX_MANIFEST:
        raise ValueError("event sidecar exceeds 32 KiB")

    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("duplicate event sidecar field")
            fields[key] = value
        return fields

    data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    if not isinstance(data, dict) or data.keys() != {"events"}:
        raise ValueError("sidecar must contain exactly one events list")
    rows = data["events"]
    if not isinstance(rows, list) or not 1 <= len(rows) <= MAX_EVENTS:
        raise ValueError("choose 1–32 authored event anchors")
    mapping = {}
    for order, row in enumerate(rows, 1):
        if not isinstance(row, dict) or row.keys() != {"id", "date", "characters", "paragraph", "text"}:
            raise ValueError("each event requires exactly id, date, characters, paragraph and text")
        event_id, label, people, paragraph, text = (row[key] for key in ("id", "date", "characters", "paragraph", "text"))
        if not isinstance(event_id, str) or not IDENT.fullmatch(event_id):
            raise ValueError("event IDs must start with a lowercase ASCII letter, then letters, digits, hyphen or underscore")
        if (not isinstance(label, str) or not label or label.strip() != label or len(label.encode("utf-8")) > 128
                or any(ord(c) < 32 or c in "\x7f\x85\u2028\u2029" for c in label)):
            raise ValueError("author an exact, nonempty, single-line date label of at most 128 UTF-8 bytes")
        if (not isinstance(people, list) or len(people) > 8
                or any(not isinstance(person, str) or not IDENT.fullmatch(person) for person in people)
                or len(set(people)) != len(people)):
            raise ValueError("provide up to eight distinct explicit character IDs per event")
        if type(paragraph) is not int or not 1 <= paragraph <= MAX_LINES or paragraph in mapping:
            raise ValueError("event source paragraph numbers must be positive and distinct")
        if (not isinstance(text, str) or not text.strip(" \t\u3000") or len(text.encode("utf-8")) > 512
                or any(c in text for c in "\x00\r\n")):
            raise ValueError("event text must be the exact single physical paragraph of at most 512 UTF-8 bytes")
        mapping[paragraph] = {**row, "manifest_ordinal": order}
    return mapping


def story_review(source: bytes, manifest: bytes) -> dict:
    if len(source) > MAX_SOURCE or b"\x00" in source or b"\r" in source.replace(b"\r\n", b""):
        raise ValueError("source must be UTF-8 TXT with LF or CRLF and at most 4 MiB")
    text = source.decode("utf-8-sig")
    if text.count("\n") >= MAX_LINES:
        raise ValueError("source exceeds the physical line budget")
    selected = load_manifest(manifest)
    observed, findings, character_refs = [], [], {}
    previous_ids = {}
    previous_dated = None
    paragraph = offset = 0
    for line_number, line in enumerate(text.split("\n"), 1):
        body = line.removesuffix("\r")
        if body.strip(" \t\u3000"):
            paragraph += 1
            if paragraph in selected:
                row = selected[paragraph]
                if row["text"] != body:
                    raise ValueError(f"event anchor at paragraph {paragraph} no longer matches exactly")
                event_index = len(observed) + 1
                observed.append({
                    "source_ordinal": event_index, "manifest_ordinal": row["manifest_ordinal"],
                    "id": row["id"], "date_label": row["date"], "characters": row["characters"],
                    "source": {"paragraph": paragraph, "line": line_number,
                               "start": offset, "end": offset + len(body)},
                })
                for person in row["characters"]:
                    character_refs.setdefault(person, []).append(event_index)
                if row["id"] in previous_ids:
                    first_index, first_label = previous_ids[row["id"]]
                    findings.append({"code": "duplicate_event_id", "events": [first_index, event_index]})
                    if first_label != row["date"]:
                        findings.append({"code": "conflicting_declared_date_labels", "events": [first_index, event_index]})
                else:
                    previous_ids[row["id"]] = (event_index, row["date"])
                label = row["date"]
                if ISO_LABEL.fullmatch(label):
                    try:
                        day = date.fromisoformat(label)
                    except ValueError:
                        findings.append({"code": "invalid_iso_shaped_date_label", "events": [event_index]})
                    else:
                        if previous_dated is not None and day < previous_dated[1]:
                            findings.append({"code": "earlier_iso_label_in_source_order",
                                             "events": [previous_dated[0], event_index]})
                        previous_dated = (event_index, day)
        offset += len(line) + 1

    if len(observed) != len(selected):
        raise ValueError("one or more event paragraphs are not present")
    return {
        "kind": "authored-story-event-review-v1",
        "source_sha256": hashlib.sha256(source).hexdigest(),
        "sidecar_sha256": hashlib.sha256(manifest).hexdigest(),
        "source_basis": "utf8_input_after_optional_bom",
        "offset_unit": "unicode_code_point",
        "disposition": "review_only_source_order_is_not_story_chronology",
        "events": observed,
        "character_references": [{"id": person, "events": events} for person, events in character_refs.items()],
        "findings": findings,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("sidecar", type=Path)
    parser.add_argument("report", type=Path, help="new local review report")
    args = parser.parse_args()
    try:
        report = story_review(read_bounded(args.source, MAX_SOURCE), read_bounded(args.sidecar, MAX_MANIFEST))
        write_new(args.report, (json.dumps(report, ensure_ascii=False, indent=2) + "\n").encode("utf-8"))
    except (OSError, ValueError, RecursionError) as error:
        print(f"Story event review refused: {error}", file=sys.stderr)
        return 1
    print("Wrote review-only evidence; neither story order nor manuscript changed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
