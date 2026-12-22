from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from autobookforge.core.cleaner import prepare
from approve_cleaner_draft import SCHEMA, validate
from review_cleaner_fidelity import evaluate

SOURCE = ("\ufeff第一章 门\r\n\r\n门环映出两点光。\r\n"
          "请记住本站域名：www.example.com\r\n远处  还有一束光。\r\n").encode()


def decision(raw, report, candidate, outcome="accept"):
    return json.dumps({"schema": SCHEMA, "decision": outcome, "source_sha256": sha256(raw).hexdigest(),
                       "report_sha256": sha256(report).hexdigest(), "draft_utf8_sha256": candidate}).encode()


def report_bytes(report):
    return (json.dumps(report, ensure_ascii=True, indent=2) + "\n").encode()


class ApprovedCleanerDraft(unittest.TestCase):
    def test_real_two_command_workflow_uses_actual_prepare_and_no_overwrite(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            source, report, review, output = [root / n for n in ("original.txt", "report.json", "review.json", "new.txt")]
            source.write_bytes(SOURCE)
            tools = Path(__file__).parent
            subprocess.run([sys.executable, "-B", str(tools / "review_cleaner_fidelity.py"), str(source), str(report),
                            "--profile", "with-ad-rules", "--normalize-spaces"], check=True, capture_output=True)
            report_raw = report.read_bytes()
            self.assertFalse(output.exists())
            review.write_bytes(decision(SOURCE, report_raw, json.loads(report_raw)["draft_utf8_sha256"]))
            cli = [sys.executable, "-B", str(tools / "approve_cleaner_draft.py"), *map(str, (source, report, review, output))]
            receipt = json.loads(subprocess.run(cli, check=True, capture_output=True).stdout)
            expected = prepare(SOURCE.decode("utf-8-sig"), filename=source.name, remove_ads=True,
                               normalize_spaces=True, smart_linebreak=False, paragraph_indent=False).text.encode()
            self.assertEqual(output.read_bytes(), expected)
            self.assertNotIn(b"\r", expected)
            self.assertFalse(expected.startswith(b"\xef\xbb\xbf"))
            self.assertEqual(receipt["output_sha256"], sha256(expected).hexdigest())
            self.assertEqual(source.read_bytes(), SOURCE)
            self.assertFalse(receipt["publication_approved"])
            self.assertNotEqual(subprocess.run(cli, capture_output=True).returncode, 0)
            self.assertEqual(output.read_bytes(), expected)

    def test_veto_stale_source_or_options_report_candidate_and_basename(self):
        report, _ = evaluate(SOURCE, "original.txt", remove_ads=True)
        raw = report_bytes(report)
        selected = report["draft_utf8_sha256"]
        changed_options = report_bytes(dict(report, options=dict(report["options"], remove_ads=False)))
        for original, name, trail, review, error in (
            (SOURCE, "original.txt", raw, decision(SOURCE, raw, selected, "veto"), "veto"),
            (SOURCE + b"x", "original.txt", raw, decision(SOURCE, raw, selected), "must bind"),
            (SOURCE, "renamed.txt", raw, decision(SOURCE, raw, selected), "stale"),
            (SOURCE, "original.txt", raw, decision(SOURCE, raw, "0" * 64), "stale"),
            (SOURCE, "original.txt", changed_options, decision(SOURCE, changed_options, selected), "stale"),
            (SOURCE, "original.txt", raw + b" ", decision(SOURCE, raw + b" ", selected), "stale"),
        ):
            with self.subTest(error=error), self.assertRaisesRegex(ValueError, error):
                validate(original, name, trail, review)

    def test_truncated_report_refused_even_with_accept(self):
        source = "\n".join(row for n in range(70) for row in (f"Unique row {n}.", f"Space marker  {n}.")).encode()
        report, _ = evaluate(source, "many.txt", normalize_spaces=True)
        raw = report_bytes(report)
        with self.assertRaisesRegex(ValueError, "does not show every"):
            validate(source, "many.txt", raw, decision(source, raw, report["draft_utf8_sha256"]))
