"""Report duplicate or backward explicit labels without changing the manuscript."""
import argparse
from collections import defaultdict
from hashlib import sha256
import json
from pathlib import Path
import re
import sys

from autobookforge.core.markers import CHAPTER, CN_CLS, SECTION, VOLUME, MarkerFamily, _iter_candidates, default_families
from editorial_proposal import MAX_SOURCE, read_bounded, write_new
from review_story_events import MAX_LINES

MAX_MARKERS = 512


def audit(raw):
    if (not raw or len(raw) > MAX_SOURCE or b"\x00" in raw
            or b"\r" in raw.replace(b"\r\n", b"")):
        raise ValueError("source must be nonempty UTF-8 TXT with LF or CRLF and at most 4 MiB")
    source = raw.decode("utf-8-sig")
    if source.count("\n") >= MAX_LINES:
        raise ValueError("source exceeds physical line budget")
    lines, starts, offset = [], [], 0
    for line in source.split("\n"):
        lines.append(line.removesuffix("\r"))
        starts.append(offset)
        offset += len(line) + 1
    families = [family for family in default_families() if family.name in {
        "vol_di", "vol_scope", "chap_di", "chap_zhang_en", "chap_book_num", "chap_special", "sec_dot",
    }]
    families.append(MarkerFamily(
        "sec_di", SECTION, 80,
        re.compile(rf"^第\s*({CN_CLS}{{1,8}})\s*[节節]\s*[.:：、—-]?\s*(.{{0,44}})$"),
    ))
    # The production pre-filter preserves raw line positions and numeral
    # interpretation; discover() later discards some conflicts by design.
    markers = _iter_candidates(lines, families)
    if len(markers) > MAX_MARKERS:
        raise ValueError("too many explicit candidates for a bounded review")

    def span(marker):
        line = lines[marker.line]
        result = {"line": marker.line + 1, "start": starts[marker.line], "end": starts[marker.line] + len(line)}
        if marker.family.number_group:
            matched = marker.family.pattern.match(marker.raw)
            first, last = matched.span(marker.family.number_group)
            if marker.family.number_group2:
                last = matched.end(marker.family.number_group2)
            start = starts[marker.line] + len(line) - len(line.lstrip())
            result["number_span"] = {"start": start + first, "end": start + last}
        return result

    groups = defaultdict(list)
    scope_names = {}
    volume_line = chapter = None
    for marker in markers:
        if marker.kind == VOLUME:
            volume_line, chapter = marker.line + 1, None
        elif marker.kind == CHAPTER:
            chapter = marker
            if marker.family.name != "chap_special":
                key = ("chapter", volume_line, None)
                groups[key].append(marker)
        else:
            key = ("section", volume_line, chapter.line + 1 if chapter is not None else None)
            groups[key].append(marker)
            scope_names[key] = chapter

    findings, held = [], []
    compared = 0
    for (kind, vol, chapter_line), group in groups.items():
        scope = {"level": kind, "volume_heading_line": vol, "chapter_heading_line": chapter_line}
        reason = None
        if any(marker.number is None for marker in group):
            reason = 'unparsed_explicit_number'
        elif len({marker.family.name for marker in group}) != 1:
            reason = "mixed_numbering_families"
        elif kind == "section":
            parent = scope_names[(kind, vol, chapter_line)]
            if parent is None or parent.number is None:
                reason = "no_explicit_numbered_parent_chapter"
            elif group[0].family.name == "sec_dot" and any(
                not marker.framed or marker.display != parent.number for marker in group
            ):
                reason = "unframed_or_mismatched_dotted_section_prefix"
        if reason:
            held.append(dict(scope, reason=reason, first_candidate=span(group[0])))
            continue
        if len(group) < 2:
            continue
        compared += 1
        first_by_number, high = {}, None
        for marker in group:
            number = marker.number
            original = first_by_number.get(number)
            if original is not None:
                code = "duplicate_number"
            elif high is not None and number < high.number:
                code, original = "backward_number", high
            else:
                code = None
            if code:
                findings.append(dict(scope, code=code, earlier=span(original), current=span(marker)))
            first_by_number.setdefault(number, marker)
            if high is None or number > high.number:
                high = marker

    return {
        "kind": "structural-numbering-review-v1", "source_sha256": sha256(raw).hexdigest(),
        "source_basis": "utf8_input_after_optional_bom", "offset_unit": "unicode_code_point",
        "disposition": "review_only_no_renumbering",
        "compared_scopes": compared, "held_scopes": held,
        "findings": sorted(findings, key=lambda row: row["current"]["start"]),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        if args.source.suffix.lower() != ".txt" or args.output.suffix.lower() != ".json":
            raise ValueError("choose an explicit TXT source and new JSON report")
        result = audit(read_bounded(args.source, MAX_SOURCE))
        write_new(args.output, (json.dumps(result, ensure_ascii=True, indent=2) + "\n").encode())
    except (ValueError, OSError) as exc:
        print(f"Structural numbering review refused: {exc}", file=sys.stderr)
        return 1
    print("Wrote an advisory only; no labels or source bytes changed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
