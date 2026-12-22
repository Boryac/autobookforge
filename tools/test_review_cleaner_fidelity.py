from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from autobookforge.core.cleaner import prepare
from review_cleaner_fidelity import inspect

MARK = "请记住本站域名：www.example.com"
RAW = ("\ufeff第一章 门\r\n\r\n门环映出两点光。\r\n" + MARK + "\r\n远处  还有一束光。\r\n").encode()


class CleanerFidelity(unittest.TestCase):
    def test_real_cli_emits_exact_regions_no_prose_no_draft_or_overwrite(self):
        with tempfile.TemporaryDirectory() as td:
            source, output = Path(td) / "proof.txt", Path(td) / "review.json"
            source.write_bytes(RAW)
            cli = [sys.executable, "-B", str(Path(__file__).with_name("review_cleaner_fidelity.py")),
                   str(source), str(output), "--profile", "with-ad-rules"]
            subprocess.run(cli, check=True, capture_output=True)
            saved = output.read_bytes()
            review = json.loads(saved)
            self.assertEqual(review["source_sha256"], sha256(RAW).hexdigest())
            self.assertEqual(review["production_cleaner_stats"]["ads_removed"], 1)
            self.assertEqual(review["newline_evidence"]["source_crlf"], 5)
            group, = review["changed_spans"]
            span = group["source"]
            self.assertEqual(group["alignment"], "delete")
            self.assertEqual((span["first_line"], span["end_line_exclusive"]), (4, 5))
            self.assertEqual(RAW.decode("utf-8-sig")[span["start"]:span["end"]], MARK)
            self.assertNotIn(b"example.com", saved)
            self.assertEqual(set(Path(td).iterdir()), {source, output})
            self.assertNotEqual(subprocess.run(cli, capture_output=True).returncode, 0)
            self.assertEqual(source.read_bytes(), RAW)
            self.assertEqual(output.read_bytes(), saved)

    def test_exact_unapproved_preview_requires_fresh_paths_and_source_pin(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            source, report, candidate = root/"proof.txt", root/"review.json", root/"preview.txt"
            source.write_bytes(RAW)
            cli = [sys.executable, "-B", str(Path(__file__).with_name("review_cleaner_fidelity.py")),
                   str(source), str(report), "--profile", "with-ad-rules", "--draft-preview", str(candidate)]
            self.assertNotEqual(subprocess.run(cli, capture_output=True).returncode, 0)
            self.assertNotEqual(subprocess.run(cli+["--source-sha256","0"*64], capture_output=True).returncode, 0)
            self.assertEqual(set(root.iterdir()), {source})
            candidate.write_bytes(b"existing")
            self.assertNotEqual(subprocess.run(cli+["--source-sha256",sha256(RAW).hexdigest()], capture_output=True).returncode,0)
            self.assertEqual(candidate.read_bytes(),b"existing")
            self.assertFalse(report.exists())
            fresh=root/"fresh-preview.txt"
            cli[cli.index(str(candidate))]=str(fresh)
            subprocess.run(cli+["--source-sha256",sha256(RAW).hexdigest()],check=True,capture_output=True)
            data=json.loads(report.read_bytes())
            self.assertEqual(sha256(fresh.read_bytes()).hexdigest(), data["draft_utf8_sha256"])
            self.assertEqual(data["source_sha256"],sha256(RAW).hexdigest())
            self.assertNotIn(MARK.encode(),fresh.read_bytes())
            self.assertEqual(source.read_bytes(),RAW)

    def test_profile_matches_actual_prepare_and_does_not_confuse_whitespace_with_ad(self):
        result = inspect(RAW, "proof.txt", normalize_spaces=True)
        actual = prepare(RAW.decode("utf-8-sig"), filename="proof.txt", normalize_spaces=True,
                         remove_ads=False, smart_linebreak=False, paragraph_indent=False)
        self.assertEqual(result["draft_utf8_sha256"], sha256(actual.text.encode()).hexdigest())
        self.assertEqual(result["production_cleaner_stats"], actual.stats.as_dict())
        self.assertEqual(result["production_cleaner_stats"]["ads_removed"], 0)
        self.assertIn(MARK, actual.text)
        group, = result["changed_spans"]
        self.assertEqual(group["alignment"], "replace")
        bounds = group["draft"]
        self.assertEqual(actual.text[bounds["start"]:bounds["end"]], "远处 还有一束光。")

    def test_bounded_groups_and_line_rejection(self):
        raw = "\n".join(row for n in range(70) for row in (f"Unique row {n}.", f"Space marker  {n}.")).encode()
        report = inspect(raw, "many.txt", normalize_spaces=True)
        self.assertEqual((report["changed_span_count"], len(report["changed_spans"]), report["truncated"]),
                         (70, 64, True))
        with self.assertRaisesRegex(ValueError, "line budget"):
            inspect(b"Text.\n" * 2401, "large.txt")
