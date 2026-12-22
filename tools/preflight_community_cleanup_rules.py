"""Inventory one explicit local cleanup-rule JSON. Never run or install rules."""

import argparse
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
from unicodedata import category

from editorial_proposal import read_bounded, write_new


INPUT_LIMIT = 1024 * 1024
PROVENANCE_LIMIT = 4096
MAX_ROWS = 512
PROVENANCE_SCHEMA = "autobookforge.cleanup-rule-provenance.v1"
REPORT_SCHEMA = "autobookforge.cleanup-rule-inventory.v1"
LEGADO_FIELDS = {"id", "name", "group", "pattern", "replacement", "scope", "excludeScope", "isEnabled",
                 "isRegex", "scopeTitle", "scopeSource", "scopeContent", "order", "timeoutMillisecond", "previewText"}
SCRIPT = ("@js:", "<js>", "</js>", "javascript:")
URL = ("://", "www.", "file:", "data:", "content:")


def _unique(fields):
    result = {}
    for key, value in fields:
        if key in result:
            raise ValueError("duplicate JSON key")
        result[key] = value
    return result


def _not_number(_):
    raise ValueError("nonfinite number")


def _decode(raw):
    return json.loads(raw.decode("utf-8-sig"), object_pairs_hook=_unique,
                      parse_constant=_not_number)


def _line(value, *, limit=256, blank=False):
    return (isinstance(value, str) and len(value) <= limit and (blank or bool(value.strip()))
            and all(category(c) not in {"Cc", "Cf", "Cs", "Zl", "Zp"} for c in value))


def _meta(value, limit):
    return value if _line(value, limit=limit, blank=True) else None


def _integer(value, bits):
    return type(value) is int and -(1 << (bits - 1)) <= value < (1 << (bits - 1))


def _fingerprint(raw):
    return sha256(raw).hexdigest()


def _rule_content(pattern, replacement):
    if not isinstance(pattern, str) or not isinstance(replacement, str):
        return {"invalid-literal-fields"}
    content = (pattern.casefold(), replacement.casefold())
    reasons = set()
    if any(marker in field for marker in SCRIPT for field in content):
        reasons.add("script-not-supported")
    if any(marker in field for marker in URL for field in content):
        reasons.add("url-or-resource-not-supported")
    if not _line(pattern) or not _line(replacement, blank=True):
        reasons.add("outside-literal-envelope")
    if pattern == replacement:
        reasons.add("no-op")
    return reasons


def _legado(row, counts):
    if not isinstance(row, dict):
        return {}, {"invalid-row"}
    enabled = row.get("isEnabled", True)
    regex = row.get("isRegex", True)
    order = row.get("order")
    ident = row.get("id")
    name = _meta(row.get("name"), 160)
    group = _meta(row.get("group"), 160)
    scope = {field: row.get(field, default) for field, default in
             (("scopeContent", True), ("scopeTitle", False), ("scopeSource", False))}
    reasons = _rule_content(row.get("pattern"), row.get("replacement"))
    if row.keys() - LEGADO_FIELDS:
        reasons.add("unknown-rule-fields")
    if not _integer(ident, 64) or "order" in row and not _integer(order, 32) or not name:
        reasons.add("invalid-rule-identity")
    if _integer(ident, 64) and counts[ident] > 1:
        reasons.add("duplicate-rule-id")
    if type(enabled) is not bool or type(regex) is not bool or any(type(v) is not bool for v in scope.values()):
        reasons.add("invalid-rule-flags")
    if regex is True:
        reasons.add("java-regex-not-supported")
    if scope != {"scopeContent": True, "scopeTitle": False, "scopeSource": False} or any(
            row.get(key) not in (None, "") for key in ("scope", "excludeScope")):
        reasons.add("scoped-rule-not-supported")
    if (regex is True and isinstance(row.get("replacement"), str)
            and "$" in row["replacement"]):
        reasons.add("regex-template-not-supported")
    return {"rule_id": str(ident) if _integer(ident, 64) else None, "name": name, "category": group,
            "source_enabled": enabled if type(enabled) is bool else None,
            "source_order": order if _integer(order, 32) else None,
            "source_scope": {k: v if type(v) is bool else None for k, v in scope.items()}}, reasons


def _python(row, group, index):
    if not isinstance(row, dict):
        return {}, {"invalid-row"}
    fields = {"literal": "wrong", "regex": "pattern"}
    pattern_key = fields[group]
    reasons = _rule_content(row.get(pattern_key), row.get("right"))
    if row.keys() - {pattern_key, "right", "confidence", "type", "note"}:
        reasons.add("unknown-rule-fields")
    if group == "regex":
        reasons.add("unreviewed-python-regex-not-supported")
    return {"rule_id": f"{group}-{index}", "name": None, "category": _meta(row.get("type"), 160),
            "source_enabled": None, "source_order": index}, reasons


def _provenance(raw, digest):
    if raw is None:
        return {"state": "source-and-license-required"}
    if not 0 < len(raw) <= PROVENANCE_LIMIT:
        raise ValueError("provenance outside limit")
    record = _decode(raw)
    if (not isinstance(record, dict) or record.keys() != {"schema", "source", "license", "rules_sha256"}
        or record["schema"] != PROVENANCE_SCHEMA or record["rules_sha256"] != digest
        or not _line(record["source"], limit=512) or not _line(record["license"], limit=160)
        or record["license"].strip().casefold() in {"unknown", "unlicensed", "none", "待核对", "未知"}):
        raise ValueError("source/license declaration missing or stale for these bytes")
    return {"state": "declared-not-verified", "source": record["source"], "license": record["license"],
            "sha256": _fingerprint(raw)}


def preflight(raw, format_id, provenance=None):
    if not 0 < len(raw) <= INPUT_LIMIT:
        raise ValueError("rule inventory outside limit")
    digest = _fingerprint(raw)
    declared = _provenance(provenance, digest)
    data = _decode(raw)
    if format_id == "legado":
        if not isinstance(data, list) or not 1 <= len(data) <= MAX_ROWS:
            raise ValueError("expected a bounded Legado ReplaceRule array")
        counts = Counter(row["id"] for row in data if isinstance(row, dict) and _integer(row.get("id"), 64))
        rows = (_legado(row, counts) for row in data)
    elif format_id == "python-rules":
        if (not isinstance(data, dict) or data.keys() - {"version", "description", "literal", "regex"}
            or any(not isinstance(data.get(key, []), list) for key in ("literal", "regex"))
            or not 1 <= sum(len(data.get(key, [])) for key in ("literal", "regex")) <= MAX_ROWS):
            raise ValueError("expected bounded AutoBookForge literal/regex arrays")
        rows = (_python(row, group, index) for group in ("literal", "regex")
                for index, row in enumerate(data.get(group, []), 1))
    else:
        raise ValueError("choose the exact input format")
    findings = []
    for ordinal, (metadata, reasons) in enumerate(rows, 1):
        if reasons:
            state = "quarantined"
        elif metadata.get("source_enabled") is False:
            state = "upstream-disabled"
        elif provenance is None:
            state = "held-for-provenance"
        else:
            state = "manual-review-only"
        findings.append({"source_ordinal": ordinal, **metadata, "active": False,
                         "state": state, "reasons": sorted(reasons)})
    return {"schema": REPORT_SCHEMA, "format": format_id, "source_sha256": digest,
            "source_bytes": len(raw), "provenance": declared,
            "counts": dict(Counter(row["state"] for row in findings)),
            "total": len(findings), "rules": findings, "activated": 0, "rights_verified": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("rules", type=Path)
    parser.add_argument("report", type=Path)
    parser.add_argument("--format", dest="format_id", required=True, choices=("legado", "python-rules"))
    parser.add_argument("--provenance", type=Path)
    args = parser.parse_args()
    try:
        if any(p is not None and p.suffix.lower() != ".json" for p in (args.rules, args.report, args.provenance)):
            raise ValueError("choose explicit local JSON input and new report")
        raw = read_bounded(args.rules, INPUT_LIMIT)
        provenance = read_bounded(args.provenance, PROVENANCE_LIMIT) if args.provenance else None
        result = preflight(raw, args.format_id, provenance)
        write_new(args.report, (json.dumps(result, ensure_ascii=True, sort_keys=True, indent=2) + "\n").encode("ascii"))
    except (OSError, ValueError, RecursionError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
