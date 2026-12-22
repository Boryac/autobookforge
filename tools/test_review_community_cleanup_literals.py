from pathlib import Path
from tempfile import TemporaryDirectory
import json
import subprocess
import sys
import unittest

from preflight_community_cleanup_rules import PROVENANCE_SCHEMA, preflight
from review_community_cleanup_literals import DECISION, SELECTION, approved, digest, encode, preview
from manage_community_rule_versions import DECISION as VERSION_DECISION, Version, compare_versions, record_choice


def fixture(source, pattern="noise sample.", replacement="Correct sample.", *, line=3, protected=(), **flags):
    pack = encode([{"id": 812, "name": "Synthetic literal", "order": 1, "group": "fixture",
                    "pattern": pattern, "replacement": replacement, "isRegex": False,
                    "isEnabled": True, "scopeContent": True, "scopeTitle": False} | flags])
    provenance = encode({"schema": PROVENANCE_SCHEMA, "source": "local synthetic fixture",
                         "license": "CC0-1.0", "rules_sha256": digest(pack)})
    inventory = encode(preflight(pack, "legado", provenance))
    selection = encode({"schema": SELECTION, "source_sha256": digest(source), "rules_sha256": digest(pack),
                        "inventory_sha256": digest(inventory), "provenance_sha256": digest(provenance),
                        "choices": [{"rule_id": "812", "line": line}], "protected_lines": list(protected)})
    return source, pack, inventory, provenance, selection


class CommunityLiteralApprovalTest(unittest.TestCase):
    def test_actual_versioned_preview_and_apply_honor_the_manual_winner_and_rollback(self):
        original = b"\xef\xbb\xbfTitle\r\n\r\nnoise sample.\r\nUnchanged noise sample.\n"
        _, old_raw, old_inv, old_origin, _ = fixture(original, replacement="Baseline sample.")
        old = Version(old_raw, old_origin, old_inv)
        head = json.loads(old_raw)[0]
        new_raw = encode([dict(head, replacement="Selected sample."),
                          dict(head, id=813, order=-9, replacement="Not selected.")])
        new_origin = encode(dict(json.loads(old_origin), rules_sha256=digest(new_raw)))
        new = Version(new_raw, new_origin, encode(preflight(new_raw, "legado", new_origin)))
        comparison = compare_versions(old, new)
        comparison_raw = encode(comparison)
        conflict, = comparison["candidate"]["conflicts"]

        def decision(target, chosen):
            return encode({"schema": VERSION_DECISION, "comparison_sha256": digest(comparison_raw),
                           "target": target, "conflict_choices": chosen})

        selection_raw = decision("candidate", {conflict["pattern_sha256"]: "812"})
        current = encode(record_choice(old, new, comparison_raw, selection_raw))
        rolled = encode(record_choice(old, new, comparison_raw, decision("baseline", {}),
                                      previous=current, previous_decision=selection_raw))

        def inputs(version, rule, receipt=None):
            chosen = {"schema": SELECTION, "source_sha256": digest(original), "rules_sha256": digest(version.raw_rules),
                      "inventory_sha256": digest(version.raw_inventory), "provenance_sha256": digest(version.raw_provenance),
                      "choices": [{"rule_id": rule, "line": 3}], "protected_lines": []}
            if receipt is not None:
                chosen["version_receipt_sha256"] = digest(receipt)
            return original, version.raw_rules, version.raw_inventory, version.raw_provenance, encode(chosen)

        for rule in ("812", "813"):
            with self.assertRaisesRegex(ValueError, "manual conflict choice"):
                preview(*inputs(new, rule))
        with self.assertRaisesRegex(ValueError, "manual conflict choice"):
            preview(*inputs(new, "813", current), version_receipt=current)
        with self.assertRaisesRegex(ValueError, "does not match"):
            preview(*inputs(new, "812", rolled), version_receipt=rolled)
        tampered = encode(dict(json.loads(current), excluded_conflict_rule_ids=[]))
        with self.assertRaisesRegex(ValueError, "incorrect conflict exclusions"):
            preview(*inputs(new, "812", tampered), version_receipt=tampered)
        baseline_report, _ = preview(*inputs(old, "812", rolled), version_receipt=rolled)
        self.assertEqual(baseline_report["changes"][0]["after"], "Baseline sample.")

        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            files = [d / name for name in ("source.txt", "rules.json", "inventory.json", "origin.json", "choice.json")]
            for path, raw in zip(files, inputs(new, "812", current), strict=True):
                path.write_bytes(raw)
            review, author, version, output = (d / name for name in ("review.json", "author.json", "version.json", "candidate.txt"))
            version.write_bytes(current)
            tool = Path(__file__).with_name("review_community_cleanup_literals.py")

            def run(action, *tail):
                return subprocess.run([sys.executable, "-B", str(tool), action, *map(str, (*files, *tail)),
                                       "--version-receipt", str(version)], capture_output=True)

            made = run("preview", review)
            self.assertEqual(made.returncode, 0, made.stderr)
            raw_review = review.read_bytes()
            report = json.loads(raw_review)
            self.assertEqual(report["version_receipt_sha256"], digest(current))
            author.write_bytes(encode({"schema": DECISION, "decision": "accept", "review_sha256": digest(raw_review),
                                       "output_sha256": report["output_sha256"]}))
            version.write_bytes(rolled)
            refused = run("apply", review, author, output)
            self.assertNotEqual(refused.returncode, 0)
            self.assertFalse(output.exists())
            version.write_bytes(current)
            saved = run("apply", review, author, output)
            self.assertEqual(saved.returncode, 0, saved.stderr)
            self.assertEqual(output.read_bytes(), original.replace(b"noise sample.", b"Selected sample.", 1))
            self.assertEqual(files[0].read_bytes(), original)

    def test_cli_explicit_selection_preview_and_separate_exact_approval(self):
        raw = b"\xef\xbb\xbfTitle\r\n\r\nnoise sample.\r\nUnchanged noise sample.\nnoise sample.\r\n"
        inputs = fixture(raw)
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            files = [root / name for name in ("source.txt", "pack.json", "inventory.json", "origin.json", "choice.json")]
            for path, payload in zip(files, inputs, strict=True):
                path.write_bytes(payload)
            review, decision, output = (root / name for name in ("review.json", "author.json", "candidate.txt"))
            command = [sys.executable, "-B", str(Path(__file__).with_name("review_community_cleanup_literals.py"))]

            def run(action, *paths):
                return subprocess.run([*command, action, *map(str, (*files, *paths))], capture_output=True)

            staged = run("preview", review)
            self.assertEqual(staged.returncode, 0, staged.stderr)
            self.assertFalse(output.exists())
            report = json.loads(review.read_bytes())
            self.assertEqual(report["changes"], [{"rule_id": "812", "line": 3, "before": "noise sample.",
                                                  "after": "Correct sample."}])
            self.assertEqual(report["activated"], 0)
            record = {"schema": DECISION, "decision": "accept", "review_sha256": digest(review.read_bytes()),
                      "output_sha256": report["output_sha256"]}
            decision.write_bytes(encode(dict(record, decision="veto")))
            self.assertNotEqual(run("apply", review, decision, output).returncode, 0)
            self.assertFalse(output.exists())
            decision.write_bytes(encode(record))
            saved = run("apply", review, decision, output)
            self.assertEqual(saved.returncode, 0, saved.stderr)
            expected = raw.replace(b"noise sample.", b"Correct sample.", 1)
            self.assertEqual(output.read_bytes(), expected)
            self.assertNotEqual(run("apply", review, decision, output).returncode, 0)
            self.assertEqual(output.read_bytes(), expected)
            self.assertEqual([p.read_bytes() for p in files], list(inputs))

    def test_whole_line_and_builtin_or_authored_protection_are_fail_closed(self):
        for inputs in (
            fixture(b"Title\n\nThis has noise sample.\n"),
            fixture(b"Title\n\nnoise sample.\n", protected=[3]),
            fixture(b"Title\n```text\nnoise sample.\n```\n"),
            fixture(b"Title\n\n> noise sample.\n", pattern="> noise sample."),
            fixture(b"Title\n\nISBN 1234567890\n", pattern="ISBN 1234567890"),
            fixture(b"Title\n\nnoise sample.\n", replacement=""),
            fixture(b"Title\n\nnoise sample.\n", isEnabled=False),
            fixture(b"Title\n\nnoise sample.\n", isRegex=True),
        ):
            with self.subTest(source=inputs[0]), self.assertRaises(ValueError):
                preview(*inputs)

    def test_any_current_input_or_preview_bytes_change_holds(self):
        inputs = fixture(b"Title\n\nnoise sample.\n")
        report, _ = preview(*inputs)
        raw_review = encode(report)
        decision = encode({"schema": DECISION, "decision": "accept", "review_sha256": digest(raw_review),
                           "output_sha256": report["output_sha256"]})
        for index in range(len(inputs)):
            altered = list(inputs)
            altered[index] += b"\n"
            with self.subTest(index=index), self.assertRaises(ValueError):
                approved(altered, raw_review, decision)
        with self.assertRaises(ValueError):
            approved(inputs, raw_review + b"\n", decision)
