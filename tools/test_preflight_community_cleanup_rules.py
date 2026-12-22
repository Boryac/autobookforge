from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from preflight_community_cleanup_rules import MAX_ROWS, PROVENANCE_SCHEMA, preflight


def encoded(value):
    return json.dumps(value, ensure_ascii=False).encode()


def row(id=1, **changes):
    return {"id": id, "name": "Synthetic review", "group": "fixture", "pattern": "oddword",
            "replacement": "newword", "isEnabled": True, "isRegex": False, "scopeContent": True,
            "scopeTitle": False, "order": -4} | changes


def license_for(raw):
    return encoded({"schema": PROVENANCE_SCHEMA, "source": "Synthetic demo, authored locally",
                    "license": "CC0-1.0", "rules_sha256": sha256(raw).hexdigest()})


class RulePreflightTest(unittest.TestCase):
    def test_literal_metadata_is_exact_and_never_activated(self):
        raw = b"\xef\xbb\xbf" + encoded([row(id=9007199254740993), row(id=2, isEnabled=False, replacement="")])
        pending = preflight(raw, "legado")
        self.assertEqual(pending["counts"], {"held-for-provenance": 1, "upstream-disabled": 1})
        self.assertEqual(pending["source_sha256"], sha256(raw).hexdigest())
        self.assertEqual(pending["rules"][0]["rule_id"], "9007199254740993")
        self.assertEqual(pending["rules"][0]["source_order"], -4)
        self.assertEqual(pending["rules"][0]["category"], "fixture")
        self.assertEqual(pending["rules"][0]["name"], "Synthetic review")
        checked = preflight(raw, "legado", license_for(raw))
        self.assertEqual(checked["counts"], {"manual-review-only": 1, "upstream-disabled": 1})
        self.assertEqual(checked["provenance"]["state"], "declared-not-verified")
        self.assertFalse(checked["rights_verified"])
        self.assertEqual(checked["activated"], 0)
        self.assertTrue(all(not r["active"] for r in checked["rules"]))
        self.assertNotIn("oddword", str(checked))
        with self.assertRaisesRegex(ValueError, "stale"):
            preflight(raw + b"\n", "legado", license_for(raw))

    def test_unsupported_content_is_quarantined_without_entering_engine(self):
        raw = encoded([row(1, isRegex=True, pattern="(?<=x)ab", replacement="$1"),
                       row(2, replacement="@js: highRiskExpression()"),
                       row(3, pattern="https://fixture.invalid/unsafe"),
                       row(4, scopeTitle=True, scopeContent=False), row(5, scope="Book"),
                       row(6, legacyExtension=True), row(6), row(7, isEnabled=1)])
        with patch("autobookforge.corrector.rule_engine.load_rules", side_effect=AssertionError("must not run")):
            report = preflight(raw, "legado", license_for(raw))
        self.assertEqual(report["counts"], {"quarantined": 8})
        for metadata, code in zip(report["rules"], ("java-regex-not-supported", "script-not-supported",
                "url-or-resource-not-supported", "scoped-rule-not-supported", "scoped-rule-not-supported",
                "unknown-rule-fields", "duplicate-rule-id", "invalid-rule-flags"), strict=True):
            self.assertIn(code, metadata["reasons"])
            self.assertFalse(metadata["active"])
        self.assertIn("regex-template-not-supported", report["rules"][0]["reasons"])
        self.assertNotIn("highRiskExpression", str(report))

    def test_native_bundled_format_is_inventory_only_with_no_edits(self):
        source = Path(__file__).resolve().parents[1] / "src/autobookforge/corrector/data/rules.json"
        raw = source.read_bytes()
        inventory = preflight(raw, "python-rules")
        self.assertEqual(inventory["total"], sum(len(v) for k, v in json.loads(raw).items() if k in ("literal", "regex")))
        self.assertTrue(any("unreviewed-python-regex-not-supported" in r["reasons"] for r in inventory["rules"]))
        self.assertEqual(source.read_bytes(), raw)

    def test_bounds_and_cli_no_activation_or_clobber(self):
        for bad in (b'[{"id":1,"id":2}]', encoded([row(1)] * (MAX_ROWS + 1)), b'{"rules":[]}'):
            with self.assertRaises(ValueError):
                preflight(bad, "legado")
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            source, report = root / "source.json", root / "report.json"
            before = encoded([row()])
            source.write_bytes(before)
            script = Path(__file__).with_name("preflight_community_cleanup_rules.py")
            args = [sys.executable, "-B", str(script), str(source), str(report), "--format", "legado"]
            self.assertEqual(subprocess.run(args, capture_output=True).returncode, 0)
            frozen = report.read_bytes()
            self.assertEqual(json.loads(frozen)["activated"], 0)
            self.assertNotEqual(subprocess.run(args, capture_output=True).returncode, 0)
            self.assertEqual(report.read_bytes(), frozen)
            self.assertEqual(source.read_bytes(), before)
            self.assertEqual({p.name for p in root.iterdir()}, {"report.json", "source.json"})
