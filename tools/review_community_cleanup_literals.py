"""Preview exact whole-line community literals, then separately approve a new TXT copy."""

import argparse
from collections import defaultdict
from hashlib import sha256
import json
from pathlib import Path
import re

from autobookforge.core.boilerplate import AdConfig, fenced_code_rows, is_protected_watermark_line
from autobookforge.core.cleaner import HeadingJudge
from editorial_proposal import approve, encode_proposal, make_proposal, read_bounded, write_new
from preflight_community_cleanup_rules import INPUT_LIMIT, PROVENANCE_LIMIT, _decode, preflight


SELECTION = "autobookforge.community-literal-selection.v1"
REVIEW = "autobookforge.community-literal-review.v1"
DECISION = "autobookforge.community-literal-decision.v1"
SOURCE_LIMIT = 512 * 1024
INVENTORY_LIMIT = 4 * 1024 * 1024
SELECTION_LIMIT = REVIEW_LIMIT = 32 * 1024
DECISION_LIMIT = 4096
VERSION_LIMIT = 64 * 1024
VERSION_SCHEMA = "autobookforge.local-rule-version-selection.v1"
PIN = re.compile(r"[0-9a-f]{64}\Z")
PROTECTED_PREFIX = ("#", ">", "|", "```", "~~~", "<", "[", "【", "版权", "目录", "书名", "作者", "责任编辑")
RESOURCE_MARKERS = ("://", "www.", "mailto:", "isbn", "©", "doi:")


def digest(raw):
    return sha256(raw).hexdigest()


def encode(value):
    return (json.dumps(value, ensure_ascii=True, sort_keys=True, indent=2) + "\n").encode("ascii")


def _literal_map(raw_rules, format_id, allowed):
    data = _decode(raw_rules)
    if format_id == "legado":
        return {row["rule_id"]: (data[i]["pattern"], data[i]["replacement"]) for i, row in allowed}
    return {row["rule_id"]: (data["literal"][i]["wrong"], data["literal"][i]["right"]) for i, row in allowed}


def literal_groups(literals, indexed):
    groups = defaultdict(list)
    for rule, (pattern, replacement) in literals.items():
        groups[pattern].append((rule, replacement))
    conflicts, redundant = [], []
    for pattern, members in groups.items():
        if len(members) < 2:
            continue
        row = {"pattern_sha256": digest(pattern.encode("utf8")), "members": [
            {"rule_id": rule, "source_order": indexed[rule]["source_order"],
             "source_ordinal": indexed[rule]["source_ordinal"]} for rule, _ in members]}
        (conflicts if len({replacement for _, replacement in members}) > 1 else redundant).append(row)
    return conflicts, redundant


def _version_exclusions(raw_receipt, pins, conflicts):
    groups = {row["pattern_sha256"]: {member["rule_id"] for member in row["members"]} for row in conflicts}
    if raw_receipt is None:
        # Legacy manual selections remain usable for nonconflicting literals;
        # neither side of an unresolved conflicting effect may be selected.
        return {rule for members in groups.values() for rule in members}
    if not 0 < len(raw_receipt) <= VERSION_LIMIT:
        raise ValueError("current rule version receipt outside its byte bound")
    receipt = _decode(raw_receipt)
    fields = {"schema", "state", "target", "comparison_sha256", "decision_sha256", "inventory_sha256",
              "rules_sha256", "provenance_sha256", "conflict_choices", "excluded_conflict_rule_ids",
              "previous_selection_sha256", "activated", "configuration_changed", "rights_verified"}
    def is_pin(value):
        return isinstance(value, str) and PIN.fullmatch(value) is not None
    if (not isinstance(receipt, dict) or receipt.keys() != fields or receipt["schema"] != VERSION_SCHEMA
        or receipt["target"] not in ("baseline", "candidate") or not is_pin(receipt["comparison_sha256"])
        or not is_pin(receipt["decision_sha256"]) or type(receipt["activated"]) is not int or receipt["activated"] != 0
        or receipt["configuration_changed"] is not False or receipt["rights_verified"] is not False
        or any(receipt[key] != pins[key] for key in ("rules_sha256", "inventory_sha256", "provenance_sha256"))):
        raise ValueError("current version receipt does not match exact rules, inventory and provenance")
    state, previous = receipt["state"], receipt["previous_selection_sha256"]
    if not ((state == "version-selected-for-review" and previous is None)
            or (state == "rollback-recorded" and receipt["target"] == "baseline" and is_pin(previous))):
        raise ValueError("invalid recorded version/rollback state")
    selected = receipt["conflict_choices"]
    if (not isinstance(selected, dict) or selected.keys() != groups.keys()
        or any(not isinstance(rule, str) or rule not in groups[key] for key, rule in selected.items())):
        raise ValueError("current version receipt does not resolve every exact local conflict")
    excluded = {rule for key, members in groups.items() for rule in members if rule != selected[key]}
    if receipt["excluded_conflict_rule_ids"] != sorted(excluded):
        raise ValueError("current version receipt lists incorrect conflict exclusions")
    return excluded


def _protected(value, judge, ad, before_blank, after_blank):
    stripped = value.lstrip()
    return (not value.strip() or stripped.startswith(PROTECTED_PREFIX)
            or is_protected_watermark_line(stripped, ad)
            or judge.is_heading(value, before_blank, after_blank)
            or any(term in value.casefold() for term in RESOURCE_MARKERS))


def preview(raw, raw_rules, raw_inventory, raw_provenance, raw_selection, *, version_receipt=None, profile_raw=None):
    if (not 0 < len(raw) <= SOURCE_LIMIT or b"\0" in raw or b"\r" in raw.replace(b"\r\n", b"")
        or not 0 < len(raw_inventory) <= INVENTORY_LIMIT or not 0 < len(raw_selection) <= SELECTION_LIMIT):
        raise ValueError("choose bounded UTF-8 LF/CRLF source, inventory and selection")
    inventory = _decode(raw_inventory)
    if not isinstance(inventory, dict) or inventory.get("format") not in ("legado", "python-rules"):
        raise ValueError("expected an exact offline community inventory")
    format_id = inventory["format"]
    expected = preflight(raw_rules, format_id, raw_provenance)
    if raw_provenance is None or raw_inventory != encode(expected):
        raise ValueError("exact pack, provenance or disabled preflight is stale")
    selection = _decode(raw_selection)
    pins = {"source_sha256": digest(raw), "rules_sha256": digest(raw_rules),
            "inventory_sha256": digest(raw_inventory), "provenance_sha256": digest(raw_provenance)}
    if version_receipt is not None:
        pins["version_receipt_sha256"] = digest(version_receipt)
    required = {"schema", "choices", "protected_lines", *pins}
    if profile_raw is not None:
        required.add("profile")
    if (not isinstance(selection, dict) or selection.keys() != required
        or selection["schema"] != SELECTION or any(selection[key] != value for key, value in pins.items())):
        raise ValueError("explicit selection must bind source, rules, inventory and provenance")
    if not isinstance(selection["choices"], list) or not 1 <= len(selection["choices"]) <= 8:
        raise ValueError("choose one to eight whole-line replacements")
    lines = [item.removesuffix("\r") for item in raw.decode("utf-8-sig").split("\n")]
    if len(lines) > 12000:
        raise ValueError("source exceeds bounded line count")
    author_protected = selection["protected_lines"]
    if (not isinstance(author_protected, list) or len(author_protected) > 256
        or any(type(i) is not int or not 1 <= i <= len(lines) for i in author_protected)
        or len(set(author_protected)) != len(author_protected)):
        raise ValueError("protected lines must be unique physical line numbers")
    protected = set(author_protected) | {i + 1 for i in fenced_code_rows(lines)}
    eligible = [(i, row) for i, row in enumerate(expected["rules"])
                if row["state"] == "manual-review-only" and row["active"] is False]
    allowed = _literal_map(raw_rules, format_id, eligible)
    conflicts, _ = literal_groups(allowed, {row["rule_id"]: row for _, row in eligible})
    excluded = _version_exclusions(version_receipt, pins, conflicts)
    scope, profile_words = None, []
    if profile_raw is not None:
        from prepare_community_rule_profile import profile_policy

        scope, policy_lines, profile_words = profile_policy(raw, profile_raw, pins)
        if selection["profile"] != scope or author_protected != policy_lines:
            raise ValueError("selection does not match the exact current profile or its protection policy")
        if any(key not in allowed or key in excluded for key in scope["rule_priority"]):
            raise ValueError("profile priority includes a rule not eligible in the current version")
        allowed = {key: allowed[key] for key in scope["rule_priority"]}
    paragraph = {}
    for index, text in enumerate(lines, 1):
        if text.strip(" \t\u3000"):
            paragraph[index] = len(paragraph) + 1
    if paragraph:
        protected.add(next(iter(paragraph)))  # never treat the first authored line as cleanup material
    judge, ad = HeadingJudge(), AdConfig(protect_words=profile_words)
    edits, records, seen = [], [], set()
    for choice in selection["choices"]:
        if (not isinstance(choice, dict) or choice.keys() != {"rule_id", "line"}
            or not isinstance(choice["rule_id"], str) or choice["rule_id"] not in allowed
            or type(choice["line"]) is not int or choice["line"] not in paragraph or choice["line"] in seen):
            raise ValueError("choose an eligible disabled rule ID and a unique authored physical line")
        rule, line = choice["rule_id"], choice["line"]
        if rule in excluded:
            raise ValueError("no current manual conflict choice permits this literal rule")
        seen.add(line)
        before, replacement = allowed[rule]
        previous_blank = line == 1 or not lines[line-2].strip()
        next_blank = line == len(lines) or not lines[line].strip()
        if (line in protected or _protected(lines[line-1], judge, ad, previous_blank, next_blank)
            or _protected(replacement, judge, ad, previous_blank, next_blank)):
            raise ValueError("protected line or replacement; no proposal written")
        if lines[line-1] != before:
            raise ValueError("literal must match the entire selected physical line exactly")
        edits.append({"paragraph": paragraph[line], "original": before, "replacement": replacement})
        records.append({"rule_id": rule, "line": line, "before": before, "after": replacement})
    proposal, output = make_proposal(raw, edits=edits)
    if len(output) > SOURCE_LIMIT:
        raise ValueError("candidate exceeds bounded TXT size")
    report = {"schema": REVIEW, **pins, "selection_sha256": digest(raw_selection),
              "proposal_sha256": digest(encode_proposal(proposal)), "output_sha256": digest(output),
              "changes": sorted(records, key=lambda record: record["line"]),
              "activated": 0, "source_edited": False, "rights_verified": False, "publication_approved": False}
    if scope is not None:
        report["profile"] = scope
    return report, proposal


def approved(inputs, review_raw, decision_raw, *, version_receipt=None, profile_raw=None):
    if not 0 < len(review_raw) <= REVIEW_LIMIT or not 0 < len(decision_raw) <= DECISION_LIMIT:
        raise ValueError("review or decision outside input bounds")
    report, proposal = preview(*inputs, version_receipt=version_receipt, profile_raw=profile_raw)
    if review_raw != encode(report):
        raise ValueError("review no longer matches exact current evidence")
    decision = _decode(decision_raw)
    expected = {"schema": DECISION, "decision": "accept", "review_sha256": digest(review_raw),
                "output_sha256": report["output_sha256"]}
    if decision != expected:
        raise ValueError("explicit author accept of this exact review and candidate is required")
    output = approve(inputs[0], encode_proposal(proposal))
    if digest(output) != report["output_sha256"]:
        raise ValueError("reviewed candidate bytes changed")
    return output, report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    for name in ("preview", "apply"):
        action = actions.add_parser(name)
        for field in ("source", "rules", "inventory", "provenance", "selection"):
            action.add_argument(field, type=Path)
        if name == "apply":
            action.add_argument("review", type=Path)
            action.add_argument("decision", type=Path)
        action.add_argument("output", type=Path)
        action.add_argument("--version-receipt", type=Path, help="independently retained current local version choice")
        action.add_argument("--profile", type=Path, help="exact scoped book profile, if used in the selection")
    args = parser.parse_args()
    try:
        from prepare_community_rule_profile import PROFILE_LIMIT

        if args.source.suffix.lower() != ".txt" or args.output.suffix.lower() != (
                ".txt" if args.action == "apply" else ".json"):
            raise ValueError("choose explicit TXT source and the required fresh output extension")
        inputs = tuple(read_bounded(path, limit) for path, limit in
                       ((args.source, SOURCE_LIMIT), (args.rules, INPUT_LIMIT), (args.inventory, INVENTORY_LIMIT),
                        (args.provenance, PROVENANCE_LIMIT), (args.selection, SELECTION_LIMIT)))
        version = read_bounded(args.version_receipt, VERSION_LIMIT) if args.version_receipt else None
        profile = read_bounded(args.profile, PROFILE_LIMIT) if args.profile else None
        if args.action == "preview":
            report, _ = preview(*inputs, version_receipt=version, profile_raw=profile)
            write_new(args.output, encode(report))
        else:
            review_raw = read_bounded(args.review, REVIEW_LIMIT)
            output, report = approved(inputs, review_raw, read_bounded(args.decision, DECISION_LIMIT),
                                      version_receipt=version, profile_raw=profile)
            write_new(args.output, output)
            print(json.dumps({"state": "author-accepted-copy-written", "review_sha256": digest(review_raw),
                              "output_sha256": report["output_sha256"], "source_edited": False,
                              "activated": 0, "publication_approved": False}, sort_keys=True))
    except (OSError, ValueError, RecursionError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
