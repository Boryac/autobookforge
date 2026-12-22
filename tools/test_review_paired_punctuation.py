import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from review_paired_punctuation import BOM, REVIEW, SCHEMA, apply, digest, inspect, preview


def js(data):
    return json.dumps(data, ensure_ascii=True).encode()


class PunctuationReviewTests(unittest.TestCase):
    source = BOM + "\U0001f331\r\n\u300a甲\u3009\r\n余文".encode()
    edit = {"start": 5, "token": "\u3009", "replacement": "\u300b"}

    def proposal(self, edits=None, source=None):
        return js({"schema": SCHEMA, "source_sha256": digest(self.source if source is None else source),
                   "edits": [self.edit] if edits is None else edits})

    def review(self, proposal, decision="accept"):
        return js({"schema": REVIEW, "proposal_sha256": digest(proposal), "decision": decision})

    def test_cli_scan_preview_apply_preserves_bom_crlf_and_all_other_bytes(self):
        with tempfile.TemporaryDirectory() as td:
            origin, plan, decision, out = [Path(td) / n for n in ("raw.txt", "plan.json", "decision.json", "new.txt")]
            origin.write_bytes(self.source)
            proposal = self.proposal()
            plan.write_bytes(proposal)
            decision.write_bytes(self.review(proposal))
            def cli(*args):
                return subprocess.run([sys.executable, "-B", str(Path(__file__).with_name("review_paired_punctuation.py")),
                                       *map(str, args)], capture_output=True, cwd=os.getcwd(), check=True)
            scan = json.loads(cli("scan", origin).stdout)
            self.assertEqual(scan["findings"][1]["start"], 5)
            result = json.loads(cli("preview", origin, plan).stdout)
            self.assertEqual(result["findings_before"], 2)
            self.assertEqual(result["findings_after"], 0)
            self.assertFalse(out.exists())
            receipt = json.loads(cli("apply", origin, plan, decision, out).stdout)
            self.assertEqual(out.read_bytes(), self.source.replace("\u3009".encode(), "\u300b".encode()))
            self.assertEqual(origin.read_bytes(), self.source)
            self.assertEqual(receipt["output_sha256"], digest(out.read_bytes()))
            self.assertFalse(receipt["publication_approved"])

    def test_veto_stale_and_no_replace(self):
        proposal = self.proposal()
        with tempfile.TemporaryDirectory() as td:
            out = Path(td) / "new.txt"
            for raw, review in ((self.source, self.review(proposal, "veto")),
                                (self.source + b"!", self.review(proposal)),
                                (self.source, self.review(proposal + b" "))):
                with self.assertRaises(ValueError):
                    apply(raw, proposal, review, out)
                self.assertFalse(out.exists())
            out.write_bytes(b"existing")
            with self.assertRaises(FileExistsError):
                apply(self.source, proposal, self.review(proposal), out)
            self.assertEqual(out.read_bytes(), b"existing")

    def test_rejects_ambiguous_unsupported_and_findings_changed_elsewhere(self):
        for edits in ([self.edit, self.edit], [dict(self.edit, replacement="x")],
                      [dict(self.edit, start=4)], [{"start": 3, "token": "\u300a", "replacement": ""}]):
            with self.subTest(edits=edits), self.assertRaises(ValueError):
                preview(self.source, self.proposal(edits))
        self.assertEqual(inspect(("\u3009" * 51).encode())[1]["truncated"], True)

    def test_exact_offset_disambiguates_duplicate_token_and_can_delete(self):
        raw = "\u3009x\u3009 words".encode()
        proposal = self.proposal([{"start": 2, "token": "\u3009", "replacement": ""}], raw)
        patched, report = preview(raw, proposal)
        self.assertEqual(patched.decode(), "\u3009x words")
        self.assertEqual(report["findings_after"], 1)
