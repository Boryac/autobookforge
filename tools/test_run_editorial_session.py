import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from editorial_proposal import encode_proposal, make_proposal
from run_editorial_session import DECISION, digest, encoded, finish, reviewed

ORIGINAL = "甲：青色。\n\n乙：晨光。\n".encode()


def proposal(source, paragraph, old, new):
    draft, expected = make_proposal(source, paragraph, paragraph, original=old, replacement=new)
    return encode_proposal(draft), expected


def decision(step, draft, prior=None, verdict="accept"):
    return encoded({"schema": DECISION, "step": step, "proposal_sha256": digest(draft),
                    "prior_receipt_sha256": None if prior is None else digest(prior), "decision": verdict})


class EditorialSession(unittest.TestCase):
    def test_real_cli_handoff_approved_in_two_actions_and_no_clobber(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            source, step1, review1, mid, receipt, step2, review2, final = [
                root / name for name in ("original.txt", "one.json", "approve-one.json", "new-one.txt",
                                         "receipt.json", "two.json", "approve-two.json", "new-two.txt")]
            source.write_bytes(ORIGINAL)
            draft1, expected1 = proposal(ORIGINAL, 1, "青色", "浅青")
            step1.write_bytes(draft1)
            review1.write_bytes(decision(1, draft1))
            cli = [sys.executable, "-B", str(Path(__file__).with_name("run_editorial_session.py"))]
            run1 = subprocess.run([*cli, "step-one", *map(str, (source, step1, review1, mid))],
                                  check=True, capture_output=True)
            self.assertEqual(mid.read_bytes(), expected1)
            self.assertFalse(final.exists())
            receipt.write_bytes(run1.stdout)
            draft2, expected2 = proposal(mid.read_bytes(), 2, "晨光", "暮光")
            step2.write_bytes(draft2)
            review2.write_bytes(decision(2, draft2, run1.stdout))
            cmd2 = [*cli, "step-two", *map(str, (source, step1, review1, mid, receipt, step2, review2, final))]
            run2 = subprocess.run(cmd2, check=True, capture_output=True)
            self.assertEqual(final.read_bytes(), expected2)
            confirmation = json.loads(run2.stdout)
            self.assertEqual(confirmation["prior_receipt_sha256"], digest(run1.stdout))
            self.assertEqual(confirmation["output_sha256"], digest(expected2))
            self.assertFalse(confirmation["publication_approved"])
            self.assertEqual(source.read_bytes(), ORIGINAL)
            self.assertEqual(mid.read_bytes(), expected1)
            self.assertNotEqual(subprocess.run(cmd2, capture_output=True).returncode, 0)
            self.assertEqual(final.read_bytes(), expected2)

    def test_first_veto_and_second_veto_or_stale_inputs_are_refused(self):
        draft1, mid = proposal(ORIGINAL, 1, "青色", "浅青")
        review1 = decision(1, draft1)
        with self.assertRaisesRegex(ValueError, "veto at step 1"):
            reviewed(ORIGINAL, draft1, decision(1, draft1, verdict="veto"), step=1)
        _, receipt = reviewed(ORIGINAL, draft1, review1, step=1)
        draft2, _ = proposal(mid, 2, "晨光", "暮光")
        review2 = decision(2, draft2, receipt)
        for inter, prior, plan2, choice2, why in (
            (mid + b"!", receipt, draft2, review2, "receipt or intermediate"),
            (mid, receipt + b" ", draft2, decision(2, draft2, receipt + b" "), "receipt or intermediate"),
            (mid, receipt, draft2 + b" ", review2, "human decision"),
            (mid, receipt, draft2, decision(2, draft2), "human decision"),
            (mid, receipt, draft2, decision(2, draft2, receipt, "veto"), "veto at step 2"),
        ):
            with self.subTest(why=why), self.assertRaisesRegex(ValueError, why):
                finish(ORIGINAL, draft1, review1, inter, prior, plan2, choice2)
        stale_second, _ = proposal(ORIGINAL, 2, "晨光", "暮光")
        with self.assertRaisesRegex(ValueError, "stale source"):
            finish(ORIGINAL, draft1, review1, mid, receipt, stale_second,
                   decision(2, stale_second, receipt))
