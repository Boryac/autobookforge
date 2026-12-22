"""Find exact adjacent repeated paragraph blocks in author-selected chapter bodies."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import sys

from autobookforge.core.markers import CHAPTER, _iter_candidates, default_families
from check_publisher_asset import unique_fields
from editorial_proposal import MAX_SOURCE, read_bounded, write_new
from review_story_events import MAX_LINES, MAX_MANIFEST

SCHEMA = "autobookforge.repeated-paragraph-scope.v1"
MAX_FINDINGS = 32


def paragraphs(source, lines, starts, first, stop):
    index = first
    while index < stop:
        if not lines[index].strip():
            index += 1
            continue
        begin = index
        while index < stop and lines[index].strip():
            index += 1
        end = index - 1
        bounds = {"first_line": begin + 1, "last_line": end + 1,
                  "start": starts[begin], "end": starts[end] + len(lines[end])}
        yield source[bounds["start"]:bounds["end"]], bounds


def runs(items):
    tokens = [item[0] for item in items]
    size, start = len(tokens), 0
    while start + 4 <= size:
        for width in range(2, min(6, (size - start) // 2) + 1):
            first = tokens[start:start + width]
            if all(token == first[0] for token in first[1:]) or first != tokens[start + width:start + 2 * width]:
                continue
            copies = 2
            while (start + (copies + 1) * width <= size
                   and first == tokens[start + copies * width:start + (copies + 1) * width]):
                copies += 1
            break
        else:
            start += 1
            continue
        final = start + width * copies - 1
        yield {
            "code": "exact_adjacent_repeated_paragraph_block",
            "first_paragraph": start + 1, "last_paragraph": final + 1,
            "paragraphs_per_copy": width, "copies": copies,
            "first_copy": {"first_line": items[start][1]["first_line"],
                           "last_line": items[start + width - 1][1]["last_line"],
                           "start": items[start][1]["start"], "end": items[start + width - 1][1]["end"]},
            "run": {"first_line": items[start][1]["first_line"], "last_line": items[final][1]["last_line"],
                    "start": items[start][1]["start"], "end": items[final][1]["end"]},
        }
        start = final + 1


def inspect(raw, declared):
    if (not raw or len(raw) > MAX_SOURCE or b"\x00" in raw
            or b"\r" in raw.replace(b"\r\n", b"")):
        raise ValueError("source must be nonempty UTF-8 TXT with LF or CRLF and at most 4 MiB")
    source = raw.decode("utf-8-sig")
    if source.count("\n") >= MAX_LINES or len(declared) > MAX_MANIFEST:
        raise ValueError("source line or sidecar budget exceeded")
    spec = json.loads(declared.decode("utf-8"), object_pairs_hook=unique_fields)
    pin = sha256(raw).hexdigest()
    if (not isinstance(spec, dict) or spec.keys() != {"schema", "source_sha256", "chapters"}
            or spec["schema"] != SCHEMA or spec["source_sha256"] != pin):
        raise ValueError("sidecar does not bind the exact current manuscript")
    scope = spec["chapters"]
    if (not isinstance(scope, list) or not 1 <= len(scope) <= 16
            or any(type(item) is not int or not 1 <= item <= 128 for item in scope)
            or len(set(scope)) != len(scope)):
        raise ValueError("select 1–16 distinct positive explicit chapter ordinals")
    lines, starts, offset = [], [], 0
    for line in source.split("\n"):
        lines.append(line.removesuffix("\r"))
        starts.append(offset)
        offset += len(line) + 1
    families = [family for family in default_families() if family.name in {
        "chap_di", "chap_zhang_en", "chap_special", "vol_di", "vol_scope",
    }]
    marks = _iter_candidates(lines, families)
    if (not 1 <= len(marks) <= 128 or max(scope) > len(marks)
            or any(mark.kind != CHAPTER or mark.number is None for mark in marks)
            or len({mark.family.name for mark in marks}) != 1
            or any(right.number != left.number + 1 for left, right in zip(marks, marks[1:]))):
        raise ValueError("scope requires one unambiguous, consecutively numbered chapter family")
    result = {
        "kind": "repeated-paragraph-review-v1", "source_sha256": pin,
        "sidecar_sha256": sha256(declared).hexdigest(), "selected_chapters": scope,
        "source_basis": "utf8_input_after_optional_bom", "offset_unit": "unicode_code_point",
        "disposition": "review_only_may_be_intentional_refrain",
        "truncated": False, "findings": [],
    }
    for ordinal in scope:
        mark = marks[ordinal - 1]
        end = marks[ordinal].line if ordinal < len(marks) else len(lines)
        items = list(paragraphs(source, lines, starts, mark.line + 1, end))
        for finding in runs(items):
            if len(result["findings"]) >= MAX_FINDINGS:
                result["truncated"] = True
                return result
            result["findings"].append(dict(
                finding, chapter_ordinal=ordinal, chapter_heading_line=mark.line + 1,
                printed_chapter_number=mark.number,
            ))
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("scope", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        if args.source.suffix.lower() != ".txt" or args.output.suffix.lower() != ".json":
            raise ValueError("choose explicit TXT input and a new JSON report")
        result = inspect(read_bounded(args.source, MAX_SOURCE), read_bounded(args.scope, MAX_MANIFEST))
        write_new(args.output, (json.dumps(result, ensure_ascii=True, indent=2) + "\n").encode())
    except (ValueError, OSError, RecursionError) as error:
        print(f"Repeated-paragraph review refused: {error}", file=sys.stderr)
        return 1
    print("Wrote review-only evidence; no repetitions were removed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
