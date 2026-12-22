"""Review adjacent identical CJK sentences on explicitly selected prose lines."""
from __future__ import annotations

import argparse
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import re
import sys

from autobookforge.core.boilerplate import AdConfig, URL_RE, _BARE_HOST_RE, is_protected_watermark_line
from autobookforge.corrector.typography_advice import MAX_NESTING, PAIRS
from editorial_proposal import MAX_SOURCE, read_bounded, write_new
from review_cross_chapter_repetition import MAX_MANIFEST, _has_control, confirmed_chapter_scope

MAX_SELECTED = 8
MAX_LINE_CHARS = 2400
MAX_SENTENCE_CHARS = 360
MIN_CJK_CHARS = 6
MAX_FINDINGS = 32
MAX_LOCATIONS = 12
_TERMINATION = re.compile(r"[。！？]")
_CJK_CHAR = re.compile(r"[\u3400-\u9fff\U00020000-\U000323af]")
_SPEAKER_OR_LABEL = re.compile(r"^\s*[^\s。！？：“”「」『』:]{1,14}\s*[：:]")
_VERSE_CUE = re.compile(r"^\s*(?:诗曰|诗云|词曰|歌曰|偈曰|吟曰|有诗为证)(?:[：:。\s]|$)")
_OPEN = PAIRS | {"“": "”", "「": "」", "『": "』", "‘": "’", "（": "）", "(": ")", "[": "]",
                 "｛": "｝", "{": "}", "«": "»", "‹": "›", "〈": "〉", "<": ">"}
_CLOSE = frozenset(_OPEN.values())
_CONTEXT_MARKS = re.compile("[" + re.escape("".join(sorted(set(_OPEN) | _CLOSE | {'"'}))) + "]")


def _context(line, stack):
    """Refuse quoted/bracketed text and carry well-identified open marks across rows."""
    uncertain = bool(stack)
    # Long unmarked prose still needs cross-row context, but only recognized
    # delimiter characters can affect this state or the nesting bound.
    for mark in _CONTEXT_MARKS.finditer(line):
        char = mark.group()
        if char == '"':
            uncertain = True
            if stack and stack[-1] == char:
                stack.pop()
            else:
                stack.append(char)
        elif char in _OPEN:
            uncertain = True
            stack.append(_OPEN[char])
        elif char in _CLOSE:
            uncertain = True
            if stack and stack[-1] == char:
                stack.pop()
        if len(stack) > MAX_NESTING:
            raise ValueError("quoted/bracketed context exceeds its safe nesting limit")
    return uncertain


def _adjacent_runs(line):
    # A line with unfinished trailing prose or emphatic/mixed terminators is not audited.
    stripped = line.rstrip(" \u3000")
    if not stripped or stripped[-1] not in "。！？" or re.search(r"[。！？]{2,}", stripped):
        return
    groups, previous, cursor = [], None, 0
    for token in _TERMINATION.finditer(stripped):
        end = token.end()
        fragment = stripped[cursor:end]
        start = cursor + len(fragment) - len(fragment.lstrip(" \u3000"))
        text = stripped[start:end]
        eligible = (len(text) <= MAX_SENTENCE_CHARS and text[0].isalnum()
                    and len(_CJK_CHAR.findall(text)) >= MIN_CJK_CHARS)
        if eligible and previous == text:
            groups[-1].append((start, end))
        else:
            groups.append([(start, end)])
        previous = text if eligible else None
        cursor = end
    yield from (group for group in groups if len(group) >= 2)


def inspect_adjacent_sentences(raw: bytes, declared: bytes, selected: list[int]) -> dict:
    if (type(selected) is not list or not 1 <= len(selected) <= MAX_SELECTED
            or any(type(n) is not int or n < 1 for n in selected) or len(set(selected)) != len(selected)):
        raise ValueError("select one to eight distinct confirmed chapter ordinals")
    scope = confirmed_chapter_scope(raw, declared)
    if max(selected) > len(scope.chapters):
        raise ValueError("selection refers to an unconfirmed chapter")
    ordered = sorted(selected)
    by_line = {}
    for ordinal in ordered:
        _, head, end, _, _ = scope.chapters[ordinal - 1]
        by_line.update((line, ordinal) for line in range(head + 1, end))
    final_line = scope.chapters[ordered[-1] - 1][2]
    stack, verse = [], False
    headings = set(scope.heads)
    counts, totals = Counter(), Counter()
    findings = []
    guard = AdConfig()

    def location(index, a, b):
        line = scope.lines[index]
        return {"line": index + 1, "start": scope.offsets[index] + a, "end": scope.offsets[index] + b,
                "byte_start": scope.byte_offsets[index] + len(line[:a].encode("utf-8")),
                "byte_end": scope.byte_offsets[index] + len(line[:b].encode("utf-8"))}

    for index in range(final_line):
        line = scope.lines[index]
        ordinal = by_line.get(index)
        if ordinal is not None:
            counts["selected_body_lines"] += 1
        if index in headings or not line.strip():
            verse = False
        if index in scope.protected:
            if ordinal is not None:
                counts["protected_scope_lines"] += 1
            continue
        uncertain = _context(line, stack)
        if _VERSE_CUE.match(line):
            verse = True
        if ordinal is None:
            continue
        if not line.strip():
            counts["blank_lines"] += 1
            continue
        if len(line) > MAX_LINE_CHARS:
            counts["overlong_lines_not_checked"] += 1
            continue
        if (uncertain or verse or _SPEAKER_OR_LABEL.match(line)
                or line.lstrip().startswith((">", "＞", "`", "#", "-", "*", "+", "——"))
                or any(token in line for token in ("`", "'", "…", "...", "://", "&quot;", "$", "?", "!"))
                or _has_control(line) or URL_RE.search(line) or _BARE_HOST_RE.search(line)
                or is_protected_watermark_line(line, guard)):
            counts["literal_or_ambiguous_lines"] += 1
            continue
        counts["plain_lines_considered"] += 1
        for run in _adjacent_runs(line):
            totals[ordinal] += 1
            if len(findings) >= MAX_FINDINGS:
                continue
            a, b = run[0]
            findings.append({
                "code": "adjacent_exact_terminated_cjk_sentence", "chapter_ordinal": ordinal,
                "sentence_sha256": sha256(line[a:b].encode("utf-8")).hexdigest(),
                "occurrences": len(run), "locations_truncated": len(run) > MAX_LOCATIONS,
                "locations": [location(index, start, stop) for start, stop in run[:MAX_LOCATIONS]],
            })
    total = sum(totals.values())
    return {
        "kind": "adjacent-sentence-review-v1", "source_sha256": scope.source_sha256,
        "scope_sha256": sha256(declared).hexdigest(), "selected_chapters": ordered,
        "source_basis": "utf8_input_after_optional_bom", "offset_unit": "unicode_code_point",
        "byte_offset_basis": "original_utf8_input_including_optional_bom",
        "disposition": "review_only_not_a_deletion_or_correction",
        "state": "review_with_unchecked_lines" if counts["overlong_lines_not_checked"] else "checked_narrow_policy",
        "inspection_counts": dict(counts), "total_groups": total,
        "findings_truncated": total > MAX_FINDINGS, "findings": findings,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("scope", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--chapter", type=int, action="append", required=True)
    args = parser.parse_args()
    try:
        if (args.source.suffix.lower() != ".txt" or args.scope.suffix.lower() != ".json"
                or args.output.suffix.lower() != ".json"):
            raise ValueError("choose explicit TXT source, JSON scope and a new JSON report")
        report = inspect_adjacent_sentences(read_bounded(args.source, MAX_SOURCE),
                                            read_bounded(args.scope, MAX_MANIFEST), args.chapter)
        write_new(args.output, (json.dumps(report, ensure_ascii=True, indent=2) + "\n").encode())
    except (ValueError, OSError, RecursionError) as error:
        print(f"Adjacent sentence review refused: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
