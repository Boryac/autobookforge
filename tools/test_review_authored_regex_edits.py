from pathlib import Path
from tempfile import TemporaryDirectory
import json
import subprocess
import sys
import unittest

from preview_authored_cleanup_regex import preview
from review_authored_regex_edits import DECISION, SELECTION, approved, digest, encode, propose
from test_preview_authored_cleanup_regex import request


def selection(source, raw_request, locators, edits):
    return encode({"schema": SELECTION, "source_sha256": digest(source), "request_sha256": digest(raw_request),
                   "locator_sha256": digest(locators), "edits": edits})


def edit(line, start, end, replacement, operation="replace"):
    return {"line": line, "start": start, "end": end, "operation": operation, "replacement": replacement}


class AuthoredRegexEditReviewTest(unittest.TestCase):
    def test_actual_cli_preserves_unselected_match_splices_literal_and_requires_acceptance(self):
        source = b"\xef\xbb\xbfTitle\r\nA abc B abc C.\nabc\r\n> abc\n"
        raw_request = request(source, "(abc)", [2, 3, 4])
        locators = encode(preview(source, raw_request))
        choice = selection(source, raw_request, locators,
                           [edit(2, 8, 11, "$1"), edit(3, 0, 3, "", operation="delete")])
        mocked = (source, raw_request, locators, choice)
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            files = [d / name for name in ("source.txt", "request.json", "locator.json", "choice.json")]
            for path, data in zip(files, mocked, strict=True):
                path.write_bytes(data)
            proposal, decision, output = (d / name for name in ("proposal.json", "author.json", "candidate.txt"))
            tool = Path(__file__).with_name("review_authored_regex_edits.py")

            def run(action, *tail):
                return subprocess.run([sys.executable, "-B", str(tool), action, *map(str, (*files, *tail))],
                                      capture_output=True)

            prepared = run("propose", proposal)
            self.assertEqual(prepared.returncode, 0, prepared.stderr)
            self.assertFalse(output.exists())
            raw_proposal = proposal.read_bytes()
            summary = json.loads(raw_proposal)
            self.assertEqual([(r["line"], r["before"], r["operation"]) for r in summary["edits"]],
                             [(2, "abc", "replace"), (3, "abc", "delete")])
            record = {"schema": DECISION, "decision": "accept", "proposal_sha256": digest(raw_proposal),
                      "output_sha256": summary["output_sha256"]}
            decision.write_bytes(encode(dict(record, decision="veto")))
            self.assertNotEqual(run("apply", proposal, decision, output).returncode, 0)
            self.assertFalse(output.exists())
            decision.write_bytes(encode(record))
            saved = run("apply", proposal, decision, output)
            self.assertEqual(saved.returncode, 0, saved.stderr)
            expected = b"\xef\xbb\xbfTitle\r\nA abc B $1 C.\n\r\n> abc\n"
            self.assertEqual(output.read_bytes(), expected)
            self.assertNotEqual(run("apply", proposal, decision, output).returncode, 0)
            self.assertEqual(output.read_bytes(), expected)
            self.assertEqual([path.read_bytes() for path in files], list(mocked))

    def test_protected_locators_truncation_and_stale_receipts_are_refused(self):
        raw = b"Title\nA abc B.\n> abc\n"
        authored = request(raw, "abc", [2, 3])
        locator = encode(preview(raw, authored))
        with self.assertRaisesRegex(ValueError, "eligible match"):
            propose(raw, authored, locator, selection(raw, authored, locator, [edit(3, 2, 5, "new")]))
        choice = selection(raw, authored, locator, [edit(2, 2, 5, "new")])
        proposal_raw = encode(propose(raw, authored, locator, choice)[0])
        decision = encode({"schema": DECISION, "decision": "accept", "proposal_sha256": digest(proposal_raw),
                           "output_sha256": json.loads(proposal_raw)["output_sha256"]})
        for i in range(4):
            inputs = [raw, authored, locator, choice]
            inputs[i] += b"\n"
            with self.subTest(i=i), self.assertRaises(ValueError):
                approved(inputs, proposal_raw, decision)
        long_source = b"Title\n" + b"x" * 66 + b"!\n"
        long_authored = request(long_source, "x", [2])
        long_locator = encode(preview(long_source, long_authored))
        with self.assertRaisesRegex(ValueError, "nontruncated"):
            propose(long_source, long_authored, long_locator,
                    selection(long_source, long_authored, long_locator, [edit(2, 1, 2, "y")]))

    def test_worker_timeout_cannot_create_proposal_even_with_forged_locator_file(self):
        source = b"Title\n" + b"a" * 420 + b"!\n"
        raw_request = request(source, "(a+)+$", [2])
        locator = encode({"state": "checked", "locators": [[2, 1, 2]], "truncated": False})
        choice = selection(source, raw_request, locator, [edit(2, 1, 2, "b")])
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            files = [d / name for name in ("source.txt", "request.json", "locator.json", "choice.json")]
            for path, data in zip(files, (source, raw_request, locator, choice), strict=True):
                path.write_bytes(data)
            output = d / "proposal.json"
            result = subprocess.run([sys.executable, "-B", str(Path(__file__).with_name("review_authored_regex_edits.py")),
                                     "propose", *map(str, (*files, output))], capture_output=True, timeout=15)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b"timed out", result.stderr)
            self.assertFalse(output.exists())
            self.assertEqual(files[0].read_bytes(), source)
