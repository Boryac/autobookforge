"""Build an explicitly selected TXT copy from one trusted cleaner comparison."""
from collections import Counter
from hashlib import sha256
import json

from .cleaner_fidelity import MAX_GROUPS, MAX_SOURCE, line_view


MAX_DECISION_BYTES = 32 * 1024
MAX_COPY_BYTES = 528 * 1024
_BOM = b"\xef\xbb\xbf"
_OPTIONS = {"remove_ads", "normalize_spaces", "smart_linebreak", "paragraph_indent"}
_MANIFEST_KEYS = {
    "schema", "source_sha256", "draft_utf8_sha256", "options", "applied",
    "materialization_authorized", "decisions",
}
_ROW_KEYS = {"ordinal", "alignment", "source", "draft", "decision"}
_RANGE_KEYS = {"first_line", "end_line_exclusive"}


def _unique_fields(items):
    result = {}
    for key, value in items:
        if key in result:
            raise ValueError("Duplicate cleaner decision field.")
        result[key] = value
    return result


def _pinned_location(location, expected):
    return (type(location) is dict and location.keys() == _RANGE_KEYS
            and all(type(location[key]) is int and location[key] == expected[key] for key in _RANGE_KEYS))


def materialize_selected_copy(raw: bytes, report: dict, draft: bytes, declared: bytes, *, confirmed: bool) -> bytes:
    """Return new bytes, never write or modify input; report must come from the same trusted evaluator run."""
    if confirmed is not True:
        raise ValueError("Explicit confirmation is required for a selected cleaner copy.")
    if (type(raw) is not bytes or not 0 < len(raw) <= MAX_SOURCE
            or type(draft) is not bytes or not 0 < len(draft) <= MAX_COPY_BYTES
            or type(declared) is not bytes or not 0 < len(declared) <= MAX_DECISION_BYTES):
        raise ValueError("Cleaner inputs exceed the local copy limits.")
    if (report.get("kind") != "cleaner-fidelity-review-v1" or report.get("truncated") is not False
            or report.get("source_sha256") != sha256(raw).hexdigest()
            or report.get("draft_utf8_sha256") != sha256(draft).hexdigest()):
        raise ValueError("Expected the complete exact current cleaner comparison.")
    try:
        manifest = json.loads(declared.decode("utf-8"), object_pairs_hook=_unique_fields)
    except (UnicodeError, RecursionError, ValueError) as exc:
        raise ValueError("Invalid cleaner decision JSON.") from exc
    if (type(manifest) is not dict or manifest.keys() != _MANIFEST_KEYS
            or manifest["schema"] != "autobookforge.web-cleaner-decisions.v1"
            or manifest["applied"] is not False or manifest["materialization_authorized"] is not False
            or manifest["source_sha256"] != report["source_sha256"]
            or manifest["draft_utf8_sha256"] != report["draft_utf8_sha256"]):
        raise ValueError("Cleaner decision identity does not match the comparison.")
    options = manifest["options"]
    if (type(options) is not dict or options.keys() != _OPTIONS
            or any(type(value) is not bool for value in options.values()) or options != report["options"]):
        raise ValueError("Cleaner decision options do not match the comparison.")
    groups = report["changed_spans"]
    decisions = manifest["decisions"]
    if (type(decisions) is not list or not 0 < len(decisions) <= MAX_GROUPS
            or len(decisions) != len(groups) or len(groups) != report["changed_span_count"]):
        raise ValueError("Expected every ordered cleaner decision.")
    accepted = []
    for ordinal, (decision, group) in enumerate(zip(decisions, groups), 1):
        if (type(decision) is not dict or decision.keys() != _ROW_KEYS
                or type(decision["ordinal"]) is not int or decision["ordinal"] != ordinal
                or decision["alignment"] != group["alignment"]
                or decision["decision"] not in ("pending", "accept", "reject")
                or any(not _pinned_location(decision[side], group[side]) for side in ("source", "draft"))):
            raise ValueError("Cleaner decision locator does not match the comparison.")
        if decision["decision"] == "accept":
            accepted.append(group)
    if not accepted:
        raise ValueError("Choose at least one supported change.")

    prefix = _BOM if raw.startswith(_BOM) else b""
    source = raw[len(prefix):].decode("utf-8")
    candidate = draft.decode("utf-8")
    source_rows, source_positions = line_view(source)
    draft_rows, _ = line_view(candidate)
    source_counts, draft_counts = Counter(source_rows), Counter(draft_rows)
    edits = []
    previous = 0
    output_bytes = len(raw)
    for group in accepted:
        old, new = group["source"], group["draft"]
        i, j = old["first_line"] - 1, new["first_line"] - 1
        if (group["alignment"] != "replace" or old["end_line_exclusive"] != i + 2
                or new["end_line_exclusive"] != j + 2
                or not 0 <= i < len(source_rows) or not 0 <= j < len(draft_rows)):
            raise ValueError("Only unambiguous single-line replacements can be selected.")
        before, after = source_rows[i], draft_rows[j]
        start, end = source_positions[i]
        if (not before or not after or before == after or start < previous
                or source_counts[before] != 1 or draft_counts[after] != 1):
            raise ValueError("Ambiguous or overlapping cleaner replacement.")
        edits.append((start, end, after))
        output_bytes += len(after.encode("utf-8")) - len(before.encode("utf-8"))
        previous = end
    if not 0 < output_bytes <= MAX_COPY_BYTES:
        raise ValueError("Selected cleaner copy exceeds the local output limit.")
    parts = [prefix]
    previous = 0
    for start, end, replacement in edits:
        parts.extend((source[previous:start].encode("utf-8"), replacement.encode("utf-8")))
        previous = end
    parts.append(source[previous:].encode("utf-8"))
    return b"".join(parts)
