"""Review author-declared relationships against exact UTF-8 manuscript evidence."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import sys

from check_publisher_asset import unique_fields
from editorial_proposal import MAX_SOURCE, read_bounded, write_new
from review_story_events import IDENT, MAX_LINES, MAX_MANIFEST

SCHEMA = "autobookforge.authored-story-relationships.v1"


def literal(value, maximum):
    return (isinstance(value, str) and bool(value) and value.strip() == value
            and not any(ord(c) < 32 or c in "\x7f\x85\u2028\u2029" for c in value)
            and len(value.encode("utf-8")) <= maximum)


def identifier(value):
    return isinstance(value, str) and bool(IDENT.fullmatch(value))


def unique_span(line, token, start):
    index = line.find(token)
    if index < 0 or line.find(token, index + 1) >= 0:
        raise ValueError("endpoint name and cue must each occur exactly once in their evidence line")
    return (start + index, start + index + len(token))


def review(raw_source, raw_manifest):
    if (len(raw_source) > MAX_SOURCE or not raw_source or b"\x00" in raw_source
            or b"\r" in raw_source.replace(b"\r\n", b"")):
        raise ValueError("source must be a nonempty UTF-8 TXT with LF or CRLF and at most 4 MiB")
    source = raw_source.decode("utf-8-sig")
    if source.count("\n") >= MAX_LINES or len(raw_manifest) > MAX_MANIFEST:
        raise ValueError("source line or sidecar budget exceeded")
    manifest = json.loads(raw_manifest.decode("utf-8"), object_pairs_hook=unique_fields)
    source_hash = sha256(raw_source).hexdigest()
    if (not isinstance(manifest, dict) or manifest.keys() != {"schema", "source_sha256", "entities", "relationships"}
            or manifest["schema"] != SCHEMA or manifest["source_sha256"] != source_hash):
        raise ValueError("sidecar does not bind the exact current manuscript bytes")
    entity_rows, edges = manifest["entities"], manifest["relationships"]
    if not isinstance(entity_rows, list) or not 2 <= len(entity_rows) <= 32 or not isinstance(edges, list) or not 1 <= len(edges) <= 24:
        raise ValueError("declare 2–32 entities and 1–24 relationships")
    names = {}
    for row in entity_rows:
        if (not isinstance(row, dict) or row.keys() != {"id", "name"} or not identifier(row["id"])
                or row["id"] in names or not literal(row["name"], 96)):
            raise ValueError("each entity needs a unique ID and exact name")
        names[row["id"]] = row["name"]

    ids, wanted = set(), {}
    for row in edges:
        if (not isinstance(row, dict) or row.keys() != {"id", "from", "to", "label", "cue", "line"}
                or not all(identifier(row[key]) for key in ("id", "from", "to")) or row["id"] in ids
                or row["from"] == row["to"] or row["from"] not in names or row["to"] not in names
                or not literal(row["label"], 96) or not literal(row["cue"], 128)
                or not literal(row["line"], 512)):
            raise ValueError("each relationship needs a unique ID, distinct known entities, label, cue and exact line")
        ids.add(row["id"])
        wanted[row["line"]] = []

    offset = 0
    for number, line in enumerate(source.split("\n"), start=1):
        body = line.removesuffix("\r")
        if body in wanted:
            matches = wanted[body]
            if len(matches) < 2:
                matches.append((number, offset))
        offset += len(line) + 1

    observed = []
    for row in edges:
        line, anchors = row["line"], wanted[row["line"]]
        if len(anchors) != 1:
            raise ValueError(f"relationship {row['id']} has a missing or ambiguous exact manuscript line")
        number, start = anchors[0]
        tokens = {"from": names[row["from"]], "to": names[row["to"]], "cue": row["cue"]}
        spans = {role: unique_span(line, token, start) for role, token in tokens.items()}
        ordered = sorted(spans.values())
        if any(left[1] > right[0] for left, right in zip(ordered, ordered[1:])):
            raise ValueError(f"relationship {row['id']} has overlapping endpoint or cue evidence")
        observed.append({
            "id": row["id"], "from": row["from"], "to": row["to"], "author_label": row["label"],
            "source": {"line": number, "start": start, "end": start + len(line),
                       "spans": {role: {"start": first, "end": last} for role, (first, last) in spans.items()}},
        })
    return {
        "kind": "authored-story-relationship-review-v1",
        "source_sha256": source_hash, "sidecar_sha256": sha256(raw_manifest).hexdigest(),
        "source_basis": "utf8_input_after_optional_bom", "offset_unit": "unicode_code_point",
        "disposition": "review_only_literal_anchors_not_semantic_verification",
        "entities": entity_rows, "relationships": observed,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("sidecar", type=Path)
    parser.add_argument("report", type=Path, help="new local review JSON")
    args = parser.parse_args()
    try:
        if args.source.suffix.lower() != ".txt" or args.report.suffix.lower() != ".json":
            raise ValueError("choose an explicit TXT source and new JSON report")
        result = review(read_bounded(args.source, MAX_SOURCE), read_bounded(args.sidecar, MAX_MANIFEST))
        write_new(args.report, (json.dumps(result, ensure_ascii=True, indent=2) + "\n").encode())
    except (OSError, ValueError, RecursionError) as error:
        print(f"Story relationship review refused: {error}", file=sys.stderr)
        return 1
    print("Wrote review-only relationship evidence. No manuscript changes.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
