"""Count author-declared literal aliases in selected, explicit manuscript chapters."""
import argparse
from collections import Counter
from hashlib import sha256
from heapq import merge
import json
from pathlib import Path
import sys

from autobookforge.core.boilerplate import fenced_code_rows
from autobookforge.core.markers import CHAPTER, VOLUME, _iter_candidates, default_families
from check_publisher_asset import unique_fields
from editorial_proposal import MAX_SOURCE, read_bounded, write_new
from review_story_events import IDENT, MAX_LINES, MAX_MANIFEST
from review_story_relationships import literal

SCHEMA = "autobookforge.authored-entity-frequency.v1"
MAX_OCCURRENCES = 250_000


def hits(text, alias, entity):
    start = text.find(alias)
    while start >= 0:
        yield start, start + len(alias), entity, alias
        start = text.find(alias, start + 1)


def chapter_counts(text, aliases, remaining):
    counts = Counter()
    groups = withheld = observed = group_size = 0
    first = None
    group_end = 0

    def finish_group():
        nonlocal groups, withheld
        if group_size == 1:
            counts[first] += 1
        elif group_size > 1:
            groups += 1
            withheld += group_size

    for start, end, entity, alias in merge(*(hits(text, alias, entity) for entity, alias in aliases)):
        observed += 1
        if observed > remaining:
            raise ValueError("literal occurrence budget exhausted; no partial counts")
        if group_size and start >= group_end:
            finish_group()
            group_size = 0
        if not group_size:
            group_end, first = end, (entity, alias)
        else:
            group_end = max(group_end, end)
        group_size += 1
    finish_group()
    return counts, groups, withheld, observed


def report(raw_source, raw_sidecar):
    if (not raw_source or len(raw_source) > MAX_SOURCE or b"\x00" in raw_source
            or b"\r" in raw_source.replace(b"\r\n", b"")):
        raise ValueError("source must be nonempty UTF-8 TXT with LF or CRLF and at most 4 MiB")
    source = raw_source.decode("utf-8-sig")
    if source.count("\n") >= MAX_LINES or len(raw_sidecar) > MAX_MANIFEST:
        raise ValueError("source line or sidecar budget exceeded")
    parsed = json.loads(raw_sidecar.decode("utf-8"), object_pairs_hook=unique_fields)
    source_hash = sha256(raw_source).hexdigest()
    if (not isinstance(parsed, dict) or parsed.keys() != {"schema", "source_sha256", "chapters", "entities"}
            or parsed["schema"] != SCHEMA or parsed["source_sha256"] != source_hash):
        raise ValueError("sidecar does not bind the exact current manuscript")
    scope, entities = parsed["chapters"], parsed["entities"]
    if (not isinstance(scope, list) or not 1 <= len(scope) <= 32
            or any(type(item) is not int or not 1 <= item <= 128 for item in scope)
            or len(set(scope)) != len(scope) or not isinstance(entities, list) or not 1 <= len(entities) <= 32):
        raise ValueError("choose 1–32 distinct explicit chapter ordinals and 1–32 entities")
    ids, aliases = set(), []
    for row in entities:
        if (not isinstance(row, dict) or row.keys() != {"id", "name", "aliases"}
                or not isinstance(row["id"], str) or not IDENT.fullmatch(row["id"]) or row["id"] in ids
                or not literal(row["name"], 96) or not isinstance(row["aliases"], list)
                or not 1 <= len(row["aliases"]) <= 8 or any(not literal(a, 96) for a in row["aliases"])
                or len(set(row["aliases"])) != len(row["aliases"])):
            raise ValueError("each entity requires a unique ID, name and 1–8 distinct literal aliases")
        ids.add(row["id"])
        aliases.extend((row["id"], alias) for alias in row["aliases"])
    if len(aliases) > 64:
        raise ValueError("at most 64 declared aliases overall")
    view = [line.removesuffix("\r") for line in source.split("\n")]
    families = [family for family in default_families() if family.name in {
        "chap_di", "chap_zhang_en", "chap_special", "vol_di", "vol_scope",
    }]
    # Global discovery may discard a conflicting chapter as non-monotonic.
    # Preserve every candidate before bounding any selected chapter body.
    # Keep source framing for the heading detector. Blank-masking before
    # discovery would create artificial boundaries around neighboring prose.
    literal_rows = set(fenced_code_rows(view))
    candidates = [mark for mark in _iter_candidates(view, families) if mark.line not in literal_rows]
    marks = []
    previous = None
    volume_line = None
    for index, mark in enumerate(candidates):
        if mark.kind == VOLUME:
            previous = None
            volume_line = mark.line + 1
            continue
        if (mark.kind != CHAPTER or mark.number is None
                or (previous is not None and (mark.family.name != previous.family.name
                                               or mark.number != previous.number + 1))):
            raise ValueError("selected ordinals require unambiguous consecutive chapter headings per volume")
        end_line = candidates[index + 1].line if index + 1 < len(candidates) else len(view)
        marks.append((mark, volume_line, end_line))
        previous = mark
    if not 1 <= len(marks) <= 128 or max(scope) > len(marks):
        raise ValueError("selected ordinals require 1–128 explicit chapter headings")

    results, remaining = [], MAX_OCCURRENCES
    for ordinal in scope:
        mark, volume_line, end_line = marks[ordinal - 1]
        rows = range(mark.line + 1, end_line)
        excluded = sum(index in literal_rows for index in rows)
        content = "\n".join(view[index] for index in rows if index not in literal_rows)
        if not content.strip():
            raise ValueError("selected chapter has no countable body text outside protected literal rows")
        counts, groups, withheld, observed = chapter_counts(content, aliases, remaining)
        remaining -= observed
        results.append({
            "chapter_ordinal": ordinal, "printed_chapter_number": mark.number,
            "heading_line": mark.line + 1, "volume_heading_line": volume_line, "ambiguous_overlap_groups": groups,
            "withheld_literal_occurrences": withheld,
            "excluded_literal_rows": excluded,
            "entities": [
                {"id": row["id"], "name": row["name"],
                 "count": sum(counts[row["id"], a] for a in row["aliases"]),
                 "aliases": [{"value": a, "count": counts[row["id"], a]} for a in row["aliases"]]}
                for row in entities
            ],
        })
    return {
        "kind": "authored-entity-frequency-review-v1",
        "source_sha256": source_hash, "sidecar_sha256": sha256(raw_sidecar).hexdigest(),
        "source_basis": "selected_explicit_chapter_bodies_excluding_headings_front_matter_and_protected_literal_rows",
        "disposition": "review_only_literal_counts_not_character_identity",
        "chapters": results,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("sidecar", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        if args.source.suffix.lower() != ".txt" or args.output.suffix.lower() != ".json":
            raise ValueError("choose an explicit TXT source and new JSON report")
        payload = report(read_bounded(args.source, MAX_SOURCE), read_bounded(args.sidecar, MAX_MANIFEST))
        write_new(args.output, (json.dumps(payload, ensure_ascii=True, indent=2) + "\n").encode())
    except (OSError, ValueError, RecursionError) as error:
        print(f"Entity frequency review refused: {error}", file=sys.stderr)
        return 1
    print("Wrote literal counts only; no manuscript changes.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
