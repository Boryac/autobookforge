"""Compare admitted UTF-8 manuscript bytes with one deterministic in-memory draft."""
from difflib import SequenceMatcher
from hashlib import sha256
import re

from .cleaner import prepare
from .boilerplate import AdConfig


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


def _evaluate(raw, filename, *, remove_ads=False, normalize_spaces=False, smart_linebreak=False, paragraph_indent=False,
              protected_literal_rows=None, ad_config=None):
    if not raw or len(raw) > MAX_SOURCE or b"\x00" in raw:
        raise ValueError("choose a nonempty UTF-8 TXT of at most 512 KiB")
    source = raw.decode("utf-8" if protected_literal_rows is not None else "utf-8-sig")
    original, before_offsets = line_view(source)
    options = {
        "remove_ads": remove_ads, "normalize_spaces": normalize_spaces,
        "smart_linebreak": smart_linebreak, "paragraph_indent": paragraph_indent,
    }
    extra = {}
    if ad_config is not None:
        extra["ad_config"] = ad_config
    if protected_literal_rows is not None:
        input_rows = LINE_BREAK.split(source)
        if (type(protected_literal_rows) is not frozenset or not protected_literal_rows
                or len(protected_literal_rows) > MAX_LINES
                or any(type(i) is not int or not 0 <= i < len(input_rows) for i in protected_literal_rows)):
            raise ValueError("invalid exact protected literal rows")
        extra["protected_literal_rows"] = protected_literal_rows
    draft = prepare(source, filename=filename, **options, **extra)
    protected_pairs = []
    if protected_literal_rows is not None:
        mapping = draft.protected_literal_line_map
        target_rows = draft.text.split("\n")
        if type(mapping) is not dict or set(mapping) != protected_literal_rows:
            raise ValueError("cleaner did not account for all exact protected literal rows")
        last_src = last_dst = -2
        for src, dst in sorted(mapping.items()):
            if (type(dst) is not int or not 0 <= dst < len(target_rows)
                    or dst <= last_dst or input_rows[src] != target_rows[dst]
                    or (src == last_src + 1 and dst != last_dst + 1)):
                raise ValueError("protected source literal or contiguous row order changed")
            protected_pairs.append({"source_row": src+1, "draft_row": dst+1})
            last_src, last_dst = src, dst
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
    result = {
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
    }
    if protected_literal_rows is not None:
        result.update(kind="cleaner-fidelity-protected-review-v1", source_basis="exact_utf8_projection",
                      protected_literal_rows=protected_pairs)
    return result, draft_bytes


def evaluate(raw, filename, *, remove_ads=False, normalize_spaces=False, smart_linebreak=False, paragraph_indent=False):
    return _evaluate(raw, filename, remove_ads=remove_ads, normalize_spaces=normalize_spaces,
                     smart_linebreak=smart_linebreak, paragraph_indent=paragraph_indent)


def evaluate_protected(raw, filename, protected_literal_rows, **options):
    return _evaluate(raw, filename, protected_literal_rows=protected_literal_rows, **options)


def evaluate_configured(raw, filename, ad_config):
    """Run the production cleaner with explicit literal-only AdConfig input."""
    if type(ad_config) is not AdConfig or ad_config.extra_patterns:
        raise ValueError("configured candidate requires a literal-only AdConfig")
    return _evaluate(raw, filename, remove_ads=True, ad_config=ad_config)


def inspect(raw, filename, *, remove_ads=False, normalize_spaces=False, smart_linebreak=False, paragraph_indent=False):
    report, _ = evaluate(raw, filename, remove_ads=remove_ads, normalize_spaces=normalize_spaces,
                         smart_linebreak=smart_linebreak, paragraph_indent=paragraph_indent)
    return report
