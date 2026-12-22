import hashlib
import json
from pathlib import Path
import shutil
import tempfile
import unittest
from unittest.mock import patch

from check_skill_package_receipt import FILE_MAX, SCHEMA, declaration, preflight


class SkillPackageReceiptTest(unittest.TestCase):
    def setUp(self):
        temp = self.enterContext(tempfile.TemporaryDirectory())
        directory = Path(temp)
        self.root = directory / "package"
        self.review = directory / "review.json"
        source = Path(__file__).resolve().parents[1] / "skills/examples/skill-alt-text-writer"
        shutil.copytree(source, self.root)
        self.plan = {"schema": SCHEMA, "name": "skill-alt-text-writer", "version": "1.0.0",
                     "author": "AutoBookForge Community", "license": "MIT", "files": {
                         p.relative_to(self.root).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest()
                         for p in self.root.rglob("*") if p.is_file()
                     }}
        self.write_plan()

    def write_plan(self):
        self.review.write_bytes(json.dumps(self.plan).encode("utf8"))

    def test_exact_shipped_fixture_is_only_a_local_match(self):
        result = preflight(self.root, self.review)
        self.assertEqual(result["files_matched"], len(self.plan["files"]))
        self.assertTrue(result["matched"])
        self.assertFalse(result["listed"])
        self.assertEqual(result["rights_review"], "not-performed")

    def test_same_version_license_substitution_and_claim_mismatch_are_rejected(self):
        path = self.root / "LICENSE"
        path.write_bytes(path.read_bytes() + b"Changed grant.")
        with self.assertRaisesRegex(ValueError, "byte mismatch"):
            preflight(self.root, self.review)
        self.plan["files"]["LICENSE"] = hashlib.sha256(path.read_bytes()).hexdigest()
        self.plan["license"] = "not the declared license"
        self.write_plan()
        with self.assertRaisesRegex(ValueError, "identity mismatch"):
            preflight(self.root, self.review)

    def test_undeclared_inventory_and_declaration_within_package_are_rejected(self):
        inner = self.root / "self-review.json"
        inner.write_bytes(self.review.read_bytes())
        with self.assertRaisesRegex(ValueError, "outside"):
            preflight(self.root, inner)
        with self.assertRaisesRegex(ValueError, "inventory"):
            preflight(self.root, self.review)

    def test_size_and_special_file_limits_in_shared_reader(self):
        skill = self.root / "SKILL.md"
        skill.write_bytes(b"x" * (FILE_MAX + 1))
        self.plan["files"]["SKILL.md"] = hashlib.sha256(skill.read_bytes()).hexdigest()
        self.write_plan()
        with self.assertRaisesRegex(ValueError, "size"):
            preflight(self.root, self.review)
        real_lstat = Path.lstat
        with patch.object(Path, "lstat", autospec=True) as lstat:
            lstat.side_effect = lambda path: real_lstat(path.parent) if path == skill else real_lstat(path)
            with self.assertRaisesRegex(ValueError, "ordinary"):
                preflight(self.root, self.review)

    def test_declaration_rejects_duplicate_and_unsafe_member_names(self):
        raw = self.review.read_bytes()
        with self.assertRaisesRegex(ValueError, "duplicate"):
            declaration(b'{"schema":"duplicate",' + raw[1:])
        self.plan["files"]["fixtures/../LICENSE"] = "0" * 64
        with self.assertRaisesRegex(ValueError, "unknown"):
            declaration(json.dumps(self.plan).encode())
