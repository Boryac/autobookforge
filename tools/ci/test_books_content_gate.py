"""Subprocess proof for the native content gate; run with ABF_CI_TEST_EXE=..."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import books_ci

SCRIPT = Path(__file__).resolve().with_name("books_ci.py")


class BooksContentGateReportTests(unittest.TestCase):
    def test_sanitizes_unknown_codes_and_rejects_nonmatching_project_or_artifacts(self):
        with tempfile.TemporaryDirectory(prefix="abf-content-receipt-") as directory:
            root = Path(directory).resolve()
            books = root / "books"
            path = books / "exact" / "Bookfile.toml"
            report = {
                "schema_version": 1, "dry_run": True, "content_gate": True,
                "publication_approved": False, "retry_bookfiles": [str(path)],
                "retry_projects": ["exact"],
                "jobs": [{
                    "outcome": "failed", "input": str(path), "bookfile": str(path),
                    "artifacts": [], "project_id": "exact", "message": "secret raw text",
                    "content_gate": {"ready": False, "errors": {"secret disguised code": 1},
                                     "warnings": {}, "infos": {}},
                }],
            }

            def run():
                result = subprocess.CompletedProcess([], 2, stdout=json.dumps(report),
                                                     stderr="secret stderr")
                with patch.object(books_ci.subprocess, "run", return_value=result):
                    return books_ci.run_batch(root / "abf", books, root, True, 5, content_gate=True)[0]

            clean = run()
            self.assertEqual(clean["jobs"][0]["content_gate"]["errors"], {"OtherPreflight": 1})
            self.assertNotIn("secret", json.dumps(clean))
            self.assertEqual(clean["retry_projects"], ["exact"])
            report["retry_projects"] = ["../escape"]
            with self.assertRaisesRegex(books_ci.CheckError, "invalid_content_gate_project"):
                run()
            report["retry_projects"] = ["exact"]
            report["jobs"][0]["artifacts"] = ["anything.epub"]
            with self.assertRaisesRegex(books_ci.CheckError, "content_gate_emitted_artifacts"):
                run()


@unittest.skipUnless(os.name == "nt" and os.environ.get("ABF_CI_TEST_EXE"),
                     "Requires an existing Windows AutoBookForge executable")
class BooksContentGateTests(unittest.TestCase):
    def test_native_one_shot_content_gate_reports_only_exact_validation_scope(self):
        supplied = Path(os.environ["ABF_CI_TEST_EXE"]).resolve(strict=True)
        with tempfile.TemporaryDirectory(prefix="abf-content-ci-") as directory:
            root = Path(directory).resolve()
            binary = root / "abf.exe"
            try:
                os.link(supplied, binary)
            except OSError:
                shutil.copy2(supplied, binary)
            inputs = []
            good_text = "# Chapter\n\nHarbor lanterns remained lit until morning."
            bad_text = "# Chapter\n\nPrivate review string with replacement \ufffd."
            for name, text in (("ready-book", good_text), ("blocked-book", bad_text)):
                here = root / "books" / name
                here.mkdir(parents=True)
                config = here / "Bookfile.toml"
                config.write_text(f"[book]\ntitle='{name}'\n[[chapters]]\nsource='chapter.md'\n",
                                  encoding="utf-8")
                source = here / "chapter.md"
                source.write_text(text, encoding="utf-8")
                inputs.extend([config, source])

            def digests():
                return [hashlib.sha256(p.read_bytes()).hexdigest() for p in inputs]

            def run(stage, extra=()):
                return subprocess.run([sys.executable, "-B", str(SCRIPT), "--abf", "abf.exe",
                                       "--books", "books", "--stage", stage, "--content-gate",
                                       *extra], cwd=root, capture_output=True,
                                      encoding="utf-8", timeout=20, check=False)

            prior = digests()
            blocked = run("gate-blocked")
            self.assertEqual(blocked.returncode, 2, blocked.stderr)
            report_path = root / "gate-blocked" / "report.json"
            self.assertTrue(report_path.is_file(), blocked.stderr)
            text = report_path.read_text(encoding="utf-8")
            report = json.loads(text)
            self.assertEqual(report.get("content_gate"), True, report)
            self.assertEqual(report["outcome"], "failed")
            self.assertEqual(report["phase"], "content_gate")
            self.assertEqual(report["artifacts"], [])
            self.assertEqual(report["publication_approved"], False)
            outcome = report["dry_run"]
            self.assertEqual(outcome["retry_projects"], ["blocked-book"])
            by_id = {job["project_id"]:job for job in outcome["jobs"]}
            self.assertEqual(by_id["ready-book"]["content_gate"]["ready"], True)
            self.assertEqual(by_id["blocked-book"]["content_gate"]["errors"], {"EncodingReplacement": 1})
            self.assertNotIn("Private review string", text)
            self.assertNotIn(json.dumps(str(root))[1:-1], text)
            self.assertEqual(digests(), prior)
            self.assertFalse(any((p.parent / "output").exists() for p in inputs))
            self.assertEqual(list((root / "gate-blocked").iterdir()), [report_path])

            (root / "books" / "blocked-book" / "chapter.md").write_text(good_text, encoding="utf-8")
            prior = digests()
            ready = run("gate-ready")
            self.assertEqual(ready.returncode, 0, ready.stderr)
            report = json.loads((root / "gate-ready" / "report.json").read_text(encoding="utf-8"))
            self.assertEqual(report["outcome"], "passed")
            self.assertEqual(report["dry_run"]["retry_projects"], [])
            self.assertEqual(report["artifacts"], [])
            self.assertEqual(digests(), prior)
            illegal = run("must-not-create", ("--build",))
            self.assertEqual(illegal.returncode, 2)
            self.assertFalse((root / "must-not-create").exists())


if __name__ == "__main__":
    unittest.main()
