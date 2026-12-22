from pathlib import Path
from tempfile import TemporaryDirectory
import json
import subprocess
import sys
import unittest

from preview_authored_cleanup_regex import MAX_MATCHES, REQUEST, digest, preview


def request(source, pattern, allowed, protected=(), *, origin="user-authored-local"):
    return json.dumps({"schema": REQUEST, "origin": origin, "source_sha256": digest(source),
                       "pattern": pattern, "allowed_lines": allowed, "protected_lines": list(protected)},
                      ensure_ascii=False).encode()


class AuthoredRegexPreviewTest(unittest.TestCase):
    def test_actual_child_reports_unicode_code_point_offsets_and_preserves_protected_locations(self):
        source = ("\ufeff\u6807\u9898\r\n"
                  "\u6b63\U0001f4d6\u6587\u4e59 \u7532\u4e59\r\n"
                  "# \u7532\u4e59\r\n"
                  "```text\r\n\u7532\u4e59\r\n```\r\n"
                  "\u7532\u4e59 protected\r\n\u7532\u4e59 https://archive.example.org/\r\n").encode()
        raw = request(source, r"\u4e59", [1, 2, 3, 5, 7, 8], protected=[7])
        report = preview(source, raw)
        self.assertEqual(report["locators"], [[2, 3, 4], [2, 6, 7]])
        self.assertEqual(report["skipped_lines"], [1, 3, 5, 7, 8])
        self.assertEqual(report["request_sha256"], digest(raw))
        self.assertFalse(report["source_edited"])
        self.assertFalse(report["replacement_performed"])
        self.assertNotIn("archive.example", str(report))
        self.assertNotIn("protected\r\n", str(report))

    def test_wrong_digest_imported_pattern_zero_width_and_locator_budget(self):
        source = b"Book title\n" + (b"x" * 100) + b"!\n"
        raw = request(source, "x", [2])
        report = preview(source, raw)
        self.assertEqual(len(report["locators"]), MAX_MATCHES)
        self.assertTrue(report["truncated"])
        with self.assertRaisesRegex(ValueError, "pinned"):
            preview(source + b"\n", raw)
        with self.assertRaisesRegex(ValueError, "user-authored"):
            preview(source, request(source, "x", [2], origin="imported-rule-pack"))
        for pattern, code in (("(?=x)", "zero-width"), ("[", "invalid-pattern")):
            with self.assertRaisesRegex(ValueError, code):
                preview(source, request(source, pattern, [2]))

    def test_real_pathological_regex_times_out_without_a_partial_report_or_source_write(self):
        source = b"Book title\n" + b"a" * 440 + b"!\n"
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            text, scope, output = root / "source.txt", root / "request.json", root / "report.json"
            text.write_bytes(source)
            authored = request(source, r"(a+)+$", [2])
            scope.write_bytes(authored)
            script = Path(__file__).with_name("preview_authored_cleanup_regex.py")
            result = subprocess.run([sys.executable, "-B", str(script), str(text), str(scope), str(output)],
                                    capture_output=True, timeout=15)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b"timed out; no partial preview", result.stderr)
            self.assertFalse(output.exists())
            self.assertEqual(text.read_bytes(), source)
            self.assertEqual(scope.read_bytes(), authored)
