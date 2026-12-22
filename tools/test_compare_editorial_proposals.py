from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest import TestCase

from editorial_proposal import encode_proposal, make_proposal


TOOL = Path(__file__).with_name("compare_editorial_proposals.py").resolve()
RAW = "\ufeff  藏书 PRIVATE-red-blue。  \r\n\r\n乙章 PRIVATE-green。\r\n丙章 PRIVATE-white。\r\n".encode()


def pin(data):
    return sha256(data).hexdigest()


def cli(source, source_pin, proposals):
    args = [sys.executable, "-B", str(TOOL), str(source), "--source-sha256", source_pin]
    for path, expected in proposals:
        args.extend(("--proposal", str(path), expected))
    return subprocess.run(args, capture_output=True, check=False, timeout=10)


class ParallelEditorialProposalTest(TestCase):
    def test_real_cli_agreement_conflict_disjoint_and_stale_inputs(self):
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source = root / "private-source.txt"
            source.write_bytes(RAW)
            first = root / "private-editor.json"
            second = root / "private-proofreader.json"
            edits = [
                [{"paragraph": 1, "original": "red", "replacement": "scarlet"},
                 {"paragraph": 2, "original": "green", "replacement": "jade"},
                 {"paragraph": 3, "original": "white", "replacement": "pearl"}],
                [{"paragraph": 1, "original": "red-blue", "replacement": "scarlet-blue"},
                 {"paragraph": 2, "original": "green", "replacement": "forest"}],
            ]
            original_proposals = []
            for file, jobs in zip((first, second), edits, strict=True):
                record, _ = make_proposal(RAW, edits=jobs)
                raw = encode_proposal(record)
                file.write_bytes(raw)
                original_proposals.append((file, raw))
            args = [(file, pin(raw)) for file, raw in original_proposals]
            result = cli(source, pin(RAW), args)
            self.assertEqual(result.returncode, 2, result.stderr)
            for private in (b"PRIVATE", b"scarlet", b"jade", b"forest", b".json", b".txt"):
                self.assertNotIn(private, result.stdout)
            summary = json.loads(result.stdout)
            self.assertEqual(summary["state"], "hold_conflicting_candidates")
            self.assertEqual(summary["counts"], {"single_proposal": 1, "same_exact_candidate": 1, "conflicting_candidates": 1})
            self.assertFalse(summary["reviewer_identity_verified"])
            self.assertFalse(summary["author_approval_verified"])
            self.assertFalse(summary["source_edited"])
            first_row, second_row, third_row = summary["paragraphs"]
            self.assertEqual((first_row["line"], first_row["byte_start"]), (1, 3))
            self.assertEqual((second_row["line"], second_row["byte_start"]), (3, RAW.index("乙章".encode())))
            self.assertEqual(second_row["byte_end"], RAW.index(b"\r\n", second_row["byte_start"]))
            self.assertEqual(first_row["alternative_input_ordinals"], [[1, 2]])
            self.assertEqual(second_row["alternative_input_ordinals"], [[1], [2]])
            self.assertEqual(third_row["alternative_input_ordinals"], [[1]])

            for invalid in [cli(source, pin(RAW), [args[0], args[0]]), cli(source, "0"*64, args)]:
                self.assertEqual((invalid.returncode, invalid.stdout), (1, b""))
            before = second.read_bytes()
            changed = json.loads(before)
            changed["selection"][0]["after"] += "FORGED"
            forged = encode_proposal(changed)
            second.write_bytes(forged)
            forged_result = cli(source, pin(RAW), [args[0], (second, pin(forged))])
            self.assertEqual((forged_result.returncode, forged_result.stdout), (1, b""))
            self.assertNotIn(b"FORGED", forged_result.stderr)
            self.assertEqual(cli(source, pin(RAW), args).returncode, 1)
            second.write_bytes(before)
            self.assertEqual(source.read_bytes(), RAW)
            for file, original in original_proposals:
                self.assertEqual(file.read_bytes(), original)
            self.assertCountEqual(root.iterdir(), [source, first, second])

    def test_no_conflicts_is_still_only_a_report(self):
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source = root / "input.txt"
            source.write_bytes(RAW)
            args = []
            for index, term in ((1, "red"), (3, "white")):
                file = root / f"choice-{index}.json"
                proposal, _ = make_proposal(RAW, index, index, original=term, replacement="selected")
                raw = encode_proposal(proposal)
                file.write_bytes(raw)
                args.append((file, pin(raw)))
            result = cli(source, pin(RAW), args)
            self.assertEqual(result.returncode, 0, result.stderr)
            summary = json.loads(result.stdout)
            self.assertEqual(summary["state"], "reported_only")
            self.assertFalse(summary["publication_approved"])
            self.assertEqual(summary["counts"]["single_proposal"], 2)
