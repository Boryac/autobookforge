from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from review_dense_blocks import inspect


def digest(raw):
    return sha256(raw).hexdigest()


class DenseBlockReviewTest(unittest.TestCase):
    def setUp(self):
        self.secret = "旁白𠮷 '" + "雨" * 70
        self.text = ("第一章\r\n\r\n" + self.secret + "\r\n  " + "灯" * 65 +
                     "\r\n \t\r\n简短一段。\r\n\r\n" + "区" * 150 + "\r\n")
        self.raw = self.text.encode("utf-8-sig")

    def test_explicit_complete_scope_precise_crlf_unicode_offsets_no_prose(self):
        result = inspect(self.raw, digest(self.raw), first_line=3, last_line=6, review_at=100)
        self.assertEqual(result["state"], "checked")
        self.assertEqual(result["blocks_examined"], 2)
        self.assertEqual(result["findings_total"], 1)
        finding, = result["findings"]
        start, end = finding["span"]["start"], finding["span"]["end"]
        self.assertEqual(self.text[start:end], self.secret + "\r\n  " + "灯" * 65)
        self.assertEqual((finding["span"]["first_line"], finding["span"]["last_line"]), (3, 4))
        self.assertEqual(finding["nonspace_code_points"], sum(not c.isspace() for c in self.text[start:end]))
        self.assertNotIn(self.secret, json.dumps(result, ensure_ascii=False))
        self.assertNotIn("第一章", json.dumps(result, ensure_ascii=False))

    def test_stale_partial_or_oversized_selection_holds_and_caps_locations(self):
        for first, last in ((4, 6), (3, 3), (3, 9999), (5, 5)):
            with self.assertRaises(ValueError):
                inspect(self.raw, digest(self.raw), first_line=first, last_line=last, review_at=100)
        with self.assertRaises(ValueError):
            inspect(self.raw + b" ", digest(self.raw), first_line=3, last_line=6, review_at=100)
        with self.assertRaises(ValueError):
            inspect(self.raw, digest(self.raw), first_line=3, last_line=6, review_at=True)
        raw = ("\n\n".join(["甲"*100] * 14)).encode()
        result = inspect(raw, digest(raw), first_line=1, last_line=27, review_at=100)
        self.assertEqual(result["findings_total"], 14)
        self.assertEqual(len(result["findings"]), 12)
        self.assertTrue(result["locations_truncated"])

    def test_cli_is_read_only_and_existing_report_is_not_overwritten(self):
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "source.txt"
            out = Path(scratch) / "review.json"
            path.write_bytes(self.raw)
            cli = Path(__file__).with_name("review_dense_blocks.py")
            command = [sys.executable, "-B", str(cli), str(path), str(out), "--sha256", digest(self.raw),
                       "--first-line", "3", "--last-line", "6", "--review-at", "100"]
            created = subprocess.run(command, capture_output=True, timeout=15)
            self.assertEqual(created.returncode, 0, created.stderr)
            first = out.read_bytes()
            self.assertEqual(json.loads(first)["findings_total"], 1)
            conflict = subprocess.run(command, capture_output=True, timeout=15)
            self.assertEqual(conflict.returncode, 1)
            self.assertEqual(out.read_bytes(), first)
            self.assertEqual(path.read_bytes(), self.raw)
