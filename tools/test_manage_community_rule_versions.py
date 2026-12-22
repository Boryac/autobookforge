from pathlib import Path
from tempfile import TemporaryDirectory
import json
import subprocess
import sys
import unittest

from manage_community_rule_versions import DECISION, Version, compare_versions, record_choice
from preflight_community_cleanup_rules import PROVENANCE_SCHEMA, preflight
from review_community_cleanup_literals import digest, encode


def make_version(*rows, source="same local fixture"):
    pack = encode([{"id": i, "name": f"Synthetic {i}", "group": "fixture", "pattern": pattern,
                    "replacement": replacement, "isRegex": False, "isEnabled": True,
                    "scopeContent": True, "scopeTitle": False, "order": order}
                   for i, pattern, replacement, order in rows])
    provenance = encode({"schema": PROVENANCE_SCHEMA, "source": source,
                         "license": "CC0-1.0", "rules_sha256": digest(pack)})
    return Version(pack, provenance, encode(preflight(pack, "legado", provenance)))


def decision(report, target, choices=None):
    return encode({"schema": DECISION, "comparison_sha256": digest(report), "target": target,
                   "conflict_choices": choices or {}})


class LocalRuleVersionTest(unittest.TestCase):
    def fixture(self):
        return (make_version((1, "synthetic text", "baseline reply", 1), (9, "retired text", "retired reply", 2)),
                make_version((1, "synthetic text", "modified reply", 99), (2, "synthetic text", "opposite reply", 1),
                             (3, "different text", "same reply", 2), (4, "different text", "same reply", 3)))

    def test_conflict_is_manual_even_when_upstream_priorities_differ(self):
        baseline, candidate = self.fixture()
        report = compare_versions(baseline, candidate)
        self.assertEqual(report["eligible_changes"], {"added": ["2", "3", "4"], "removed_or_held": ["9"],
                         "changed": [{"rule_id": "1", "reasons": ["literal-changed", "source_order"]}]})
        conflict, = report["candidate"]["conflicts"]
        redundant, = report["candidate"]["redundant"]
        self.assertEqual([r["rule_id"] for r in conflict["members"]], ["1", "2"])
        self.assertEqual([r["source_order"] for r in conflict["members"]], [99, 1])
        self.assertEqual([r["rule_id"] for r in redundant["members"]], ["3", "4"])
        self.assertNotIn("synthetic text", str(report))
        report_raw = encode(report)
        with self.assertRaisesRegex(ValueError, "manually choose"):
            record_choice(baseline, candidate, report_raw, decision(report_raw, "candidate"))
        selected_decision = decision(report_raw, "candidate", {conflict["pattern_sha256"]: "1"})
        receipt = record_choice(baseline, candidate, report_raw, selected_decision)
        self.assertEqual(receipt["inventory_sha256"], digest(candidate.raw_inventory))
        self.assertEqual(receipt["excluded_conflict_rule_ids"], ["2"])
        self.assertFalse(receipt["configuration_changed"])
        self.assertEqual(receipt["activated"], 0)

    def test_real_cli_selects_and_rolls_back_only_exact_prior_local_bytes(self):
        baseline, candidate = self.fixture()
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            args = []
            for name, version in (("old", baseline), ("new", candidate)):
                for type_id, payload in (("rules", version.raw_rules), ("origin", version.raw_provenance),
                                         ("inventory", version.raw_inventory)):
                    path = d / f"{name}-{type_id}.json"
                    path.write_bytes(payload)
                    args.append(path)
            initial = [p.read_bytes() for p in args]
            report_path, chosen, chosen_decision, rollback, rollback_decision = (d / (name + ".json") for name in
                         ("comparison", "selected", "choose", "rollback", "rollback-decision"))
            tool = Path(__file__).with_name("manage_community_rule_versions.py")

            def run(action, *tail):
                result = subprocess.run([sys.executable, "-B", str(tool), action, *map(str, (*args, *tail))],
                                        capture_output=True)
                self.assertEqual(result.returncode, 0, result.stderr)

            run("compare", report_path)
            raw = report_path.read_bytes()
            key = json.loads(raw)["candidate"]["conflicts"][0]["pattern_sha256"]
            chosen_decision.write_bytes(decision(raw, "candidate", {key: "2"}))
            run("select", report_path, chosen_decision, chosen)
            rollback_decision.write_bytes(decision(raw, "baseline"))
            run("rollback", report_path, rollback_decision, chosen, chosen_decision, rollback)
            rolled = json.loads(rollback.read_bytes())
            self.assertEqual(rolled["state"], "rollback-recorded")
            self.assertEqual(rolled["inventory_sha256"], digest(baseline.raw_inventory))
            self.assertEqual(rolled["previous_selection_sha256"], digest(chosen.read_bytes()))
            self.assertEqual([p.read_bytes() for p in args], initial)
            self.assertEqual(rolled["activated"], 0)

            with self.assertRaisesRegex(ValueError, "exact selection"):
                record_choice(baseline, candidate, raw, rollback_decision.read_bytes(),
                              previous=chosen.read_bytes() + b"\n", previous_decision=chosen_decision.read_bytes())
            with self.assertRaises(ValueError):
                compare_versions(baseline, Version(candidate.raw_rules + b"\n", candidate.raw_provenance,
                                                   candidate.raw_inventory))
            with self.assertRaisesRegex(ValueError, "same declared source"):
                compare_versions(baseline, make_version((1, "new", "other", 1), source="other reader"))
