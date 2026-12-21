"""Stdlib checks for the safe reporting and artifact boundary."""
import json
import os
from pathlib import Path
import tempfile
import time
import unittest
from unittest.mock import patch
import zipfile

import books_ci


class BooksCiTests(unittest.TestCase):
    def test_real_fixture_data_respects_report_and_redacts_raw_cli_messages(self):
        with tempfile.TemporaryDirectory() as directory:
            workspace = Path(directory).resolve(strict=True)
            books = workspace / "books"
            bookfile = books / "example" / "Bookfile.toml"
            raw = {
                "schema_version": 1, "dry_run": True, "retry_bookfiles": [str(bookfile), "/private/other"],
                "jobs": [
                    {"input": str(bookfile), "bookfile": str(bookfile), "outcome": "failed",
                     "message": "private Bookfile snippet", "artifacts": []},
                ],
            }
            with patch.object(books_ci.subprocess, "run", return_value=books_ci.subprocess.CompletedProcess(
                [], 2, stdout=json.dumps(raw), stderr="private stderr",
            )) as called:
                report, _ = books_ci.run_batch(workspace / "abf", books, workspace, True, 10)
            self.assertIn("--dry-run", called.call_args.args[0])
            self.assertIn("--json", called.call_args.args[0])
            self.assertEqual(report["retry_bookfiles"], ["books/example/Bookfile.toml"])
            self.assertEqual(report["jobs"][0]["outcome"], "failed")
            self.assertNotIn("private", json.dumps(report))

    def test_collects_only_reported_current_valid_output_under_each_project(self):
        with tempfile.TemporaryDirectory() as directory:
            workspace = Path(directory).resolve(strict=True)
            books = workspace / "books"
            project = books / "sample"
            bookfile = project / "Bookfile.toml"
            output = project / "output" / "edition"
            output.mkdir(parents=True)
            bookfile.touch()
            stage = workspace / "stage"
            stage.mkdir()
            started = time.time_ns() - 100_000_000
            epub = output / "sample.epub"
            with zipfile.ZipFile(epub, "w") as archive:
                archive.writestr("mimetype", b"application/epub+zip")
                archive.writestr("META-INF/container.xml", b"<container/>")
            stale = output / "old.pdf"
            stale.write_bytes(b"%PDF-stale")
            os.utime(stale, ns=(1, 1))
            other_source = project / "unrelated.pdf"
            other_source.write_bytes(b"%PDF-unrelated")
            job = {"bookfile":str(bookfile), "artifacts":[str(epub), str(stale)]}
            with self.assertRaisesRegex(books_ci.CheckError, "not_fresh"):
                books_ci.stage_artifacts([job], workspace, books, stage, started)
            self.assertFalse((stage / "books").exists())
            job["artifacts"] = [str(other_source)]
            with self.assertRaisesRegex(books_ci.CheckError, "outside_its_project_output"):
                books_ci.stage_artifacts([job], workspace, books, stage, started)
            job["artifacts"] = [str(epub)]
            self.assertEqual(
                books_ci.stage_artifacts([job], workspace, books, stage, started),
                ["books/sample/edition/sample.epub"],
            )
            self.assertEqual([f.name for f in (stage / "books" / "sample" / "edition").iterdir()], ["sample.epub"])

    def test_rejects_link_or_invalid_signature(self):
        with tempfile.TemporaryDirectory() as directory:
            workspace = Path(directory).resolve(strict=True)
            fake = workspace / "fake.epub"
            fake.write_bytes(b"not an EPUB")
            self.assertFalse(books_ci.artifact_is_valid(fake))
            linked = workspace / "linked.epub"
            try:
                linked.symlink_to(fake)
            except OSError:
                self.skipTest("Current Windows account cannot create a symbolic link.")
            with self.assertRaisesRegex(books_ci.CheckError, "symlink_or_reparse"):
                books_ci.checked_path(linked, workspace)
