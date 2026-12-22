"""Compare two pinned local rule inventories and record explicit selection or rollback."""

import argparse
from dataclasses import dataclass
from hashlib import sha256
from pathlib import Path

from editorial_proposal import read_bounded, write_new
from preflight_community_cleanup_rules import INPUT_LIMIT, PROVENANCE_LIMIT, _decode, preflight
from review_community_cleanup_literals import INVENTORY_LIMIT, VERSION_SCHEMA, _literal_map, encode, literal_groups


COMPARE = "autobookforge.local-rule-version-comparison.v1"
DECISION = "autobookforge.local-rule-version-decision.v1"
RECEIPT = VERSION_SCHEMA
COMPARE_LIMIT = 4 * 1024 * 1024
CHOOSE_LIMIT = 64 * 1024


def digest(raw):
    return sha256(raw).hexdigest()


@dataclass(frozen=True)
class Version:
    raw_rules: bytes
    raw_provenance: bytes
    raw_inventory: bytes


def _inspect(version):
    if not 0 < len(version.raw_inventory) <= INVENTORY_LIMIT:
        raise ValueError("inventory outside local byte bound")
    current = _decode(version.raw_inventory)
    if not isinstance(current, dict) or current.get("format") not in ("legado", "python-rules"):
        raise ValueError("expected an exact local inventory")
    fmt = current["format"]
    recomputed = preflight(version.raw_rules, fmt, version.raw_provenance)
    if version.raw_inventory != encode(recomputed):
        raise ValueError("inventory does not match exact rule and provenance bytes")
    eligible = [(i, row) for i, row in enumerate(recomputed["rules"])
                if row["state"] == "manual-review-only" and row["active"] is False]
    literals = _literal_map(version.raw_rules, fmt, eligible)
    indexed = {row["rule_id"]: row for _, row in eligible}
    conflicts, redundant = literal_groups(literals, indexed)
    record = {"rules_sha256": digest(version.raw_rules), "provenance_sha256": digest(version.raw_provenance),
              "inventory_sha256": digest(version.raw_inventory), "counts": recomputed["counts"],
              "eligible": len(literals), "conflicts": conflicts, "redundant": redundant}
    return fmt, recomputed["provenance"]["source"], record, literals, indexed


def compare_versions(baseline, candidate):
    prior_fmt, prior_source, prior, old, old_metadata = _inspect(baseline)
    new_fmt, new_source, pending, new, new_metadata = _inspect(candidate)
    if prior_fmt != new_fmt or prior_source != new_source:
        raise ValueError("compare snapshots with the same declared source and exact input format")
    added, removed, changed = [], [], []
    for rule in sorted(old.keys() | new.keys()):
        if rule not in old:
            added.append(rule)
        elif rule not in new:
            removed.append(rule)
        else:
            keys = ("name", "category", "source_order", "source_ordinal")
            reasons = (["literal-changed"] if old[rule] != new[rule] else []) + [
                key for key in keys if old_metadata[rule].get(key) != new_metadata[rule].get(key)]
            if reasons:
                changed.append({"rule_id": rule, "reasons": reasons})
    return {"schema": COMPARE, "format": prior_fmt, "baseline": prior, "candidate": pending,
            "eligible_changes": {"added": added, "removed_or_held": removed, "changed": changed},
            "activated": 0, "configuration_changed": False, "rights_verified": False}


def _selection(decision, comparison_raw):
    value = _decode(decision)
    if (not isinstance(value, dict) or value.keys() != {"schema", "comparison_sha256", "target", "conflict_choices"}
        or value["schema"] != DECISION or value["comparison_sha256"] != digest(comparison_raw)
        or value["target"] not in ("baseline", "candidate") or not isinstance(value["conflict_choices"], dict)):
        raise ValueError("choose an exact comparison, version and conflict choices")
    return value


def record_choice(baseline, candidate, comparison_raw, decision_raw, *, previous=None, previous_decision=None):
    if (not 0 < len(comparison_raw) <= COMPARE_LIMIT or not 0 < len(decision_raw) <= CHOOSE_LIMIT
        or previous is not None and not 0 < len(previous) <= CHOOSE_LIMIT):
        raise ValueError("comparison or decision outside local byte bound")
    comparison = compare_versions(baseline, candidate)
    if comparison_raw != encode(comparison):
        raise ValueError("version comparison changed; compare the exact local inputs again")
    decision = _selection(decision_raw, comparison_raw)
    target = decision["target"]
    record = comparison[target]
    conflicts = {row["pattern_sha256"]: {member["rule_id"] for member in row["members"]}
                 for row in record["conflicts"]}
    if (decision["conflict_choices"].keys() != conflicts.keys()
        or any(not isinstance(rule, str) or rule not in conflicts[key]
               for key, rule in decision["conflict_choices"].items())):
        raise ValueError("manually choose one exact rule for every conflict; priority never decides automatically")
    excluded = sorted({rule for key, members in conflicts.items() for rule in members
                       if rule != decision["conflict_choices"][key]})
    prior_sha = None
    if previous is not None or previous_decision is not None:
        if previous is None or previous_decision is None or target != "baseline":
            raise ValueError("rollback requires the prior candidate receipt and its exact decision")
        expected_prior = record_choice(baseline, candidate, comparison_raw, previous_decision)
        if expected_prior["target"] != "candidate" or previous != encode(expected_prior):
            raise ValueError("rollback requires an exact selection of the candidate from this comparison")
        prior_sha = digest(previous)
    return {"schema": RECEIPT, "state": "rollback-recorded" if prior_sha else "version-selected-for-review",
            "target": target, "comparison_sha256": digest(comparison_raw), "decision_sha256": digest(decision_raw),
            "inventory_sha256": record["inventory_sha256"], "rules_sha256": record["rules_sha256"],
            "provenance_sha256": record["provenance_sha256"], "conflict_choices": decision["conflict_choices"],
            "excluded_conflict_rule_ids": excluded,
            "previous_selection_sha256": prior_sha, "activated": 0, "configuration_changed": False,
            "rights_verified": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    for name in ("compare", "select", "rollback"):
        cmd = commands.add_parser(name)
        for field in ("old_rules", "old_provenance", "old_inventory", "new_rules", "new_provenance", "new_inventory"):
            cmd.add_argument(field, type=Path)
        if name != "compare":
            cmd.add_argument("comparison", type=Path)
            cmd.add_argument("decision", type=Path)
        if name == "rollback":
            cmd.add_argument("previous_selection", type=Path)
            cmd.add_argument("previous_decision", type=Path)
        cmd.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        def version(prefix):
            return Version(*(read_bounded(getattr(args, f"{prefix}_{field}"), limit) for field, limit in
                             (("rules", INPUT_LIMIT), ("provenance", PROVENANCE_LIMIT), ("inventory", INVENTORY_LIMIT))))
        old, new = version("old"), version("new")
        if args.action == "compare":
            result = compare_versions(old, new)
        else:
            result = record_choice(old, new, read_bounded(args.comparison, COMPARE_LIMIT),
                                   read_bounded(args.decision, CHOOSE_LIMIT),
                                   previous=read_bounded(args.previous_selection, CHOOSE_LIMIT)
                                   if args.action == "rollback" else None,
                                   previous_decision=read_bounded(args.previous_decision, CHOOSE_LIMIT)
                                   if args.action == "rollback" else None)
        if args.output.suffix.lower() != ".json":
            raise ValueError("choose a fresh JSON output")
        write_new(args.output, encode(result))
    except (OSError, ValueError, RecursionError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
