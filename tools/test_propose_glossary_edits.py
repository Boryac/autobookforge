import hashlib
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from editorial_proposal import approve
from propose_glossary_edits import propose
from review_glossary_variants import review


def encoded(value):
    return (json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode()


def selection(report, positions):
    return encoded({"review_sha256": hashlib.sha256(report).hexdigest(), "positions": positions})


class GlossaryProposalTests(unittest.TestCase):
    def test_exact_current_report_and_chosen_spans_only(self):
        source = "\ufeff📚旧称跟随\r\n\r\n旧称保留\n另一处旧称".encode()
        lexicon = encoded({"terms": [{"preferred": "新名", "variants": ["旧称"]}]})
        data = review(source, lexicon)
        report = encoded(data)
        spots = data["matches"][0]["occurrences"]
        chosen = selection(report, [spots[2], spots[0]])
        original = propose(source, lexicon, report, chosen)
        self.assertEqual(json.loads(original)["kind"], "replace-batch-v1")
        self.assertEqual(approve(source, original), "\ufeff📚新名跟随\r\n\r\n旧称保留\n另一处新名".encode())
        for bad_source, bad_lexicon, bad_report, bad_selection in (
            (source + b"!", lexicon, report, chosen),
            (source, lexicon + b" ", report, chosen),
            (source, lexicon, report + b" ", selection(report + b" ", [spots[0]])),
            (source, lexicon, report + b" ", chosen),
            (source, lexicon, report, selection(report, [spots[0], spots[0]])),
            (source, lexicon, report, selection(report, [{"start": 0, "end": 1}])),
        ):
            with self.assertRaises(ValueError):
                propose(bad_source, bad_lexicon, bad_report, bad_selection)

    def test_repeated_in_paragraph_and_overlapping_alternatives_are_withheld(self):
        for source, terms, pick in (
            (b"old old", [{"preferred": "new", "variants": ["old"]}], [0]),
            (b"ABC", [{"preferred": "D", "variants": ["AB"]}, {"preferred": "E", "variants": ["BC"]}], [0, 1]),
            (b"some red and blue", [{"preferred": "cyan", "variants": ["red", "blue"]}], [0, 1]),
        ):
            lexicon = encoded({"terms": terms})
            data = review(source, lexicon)
            report = encoded(data)
            positions = [x for hit in data["matches"] for x in hit["occurrences"]]
            with self.assertRaises(ValueError):
                propose(source, lexicon, report, selection(report, [positions[i] for i in pick]))

    def test_real_cli_chain_never_touches_original(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            source, lexicon, review_path, selected, proposal, out = (
                root / name for name in ("source.txt", "lexicon.json", "review.json", "select.json", "proposal.json", "edited.txt")
            )
            manuscript = b"Word old\r\n\r\nLeave old.\n"
            source.write_bytes(manuscript)
            lexicon.write_bytes(encoded({"terms": [{"preferred": "new", "variants": ["old"]}]}))

            def run(program, *args):
                target = Path(__file__).with_name(program)
                done = subprocess.run([sys.executable, "-X", "utf8", "-B", str(target), *map(str, args)],
                                      capture_output=True, check=False)
                self.assertEqual(done.returncode, 0, done.stderr)

            run("review_glossary_variants.py", source, lexicon, review_path)
            raw = review_path.read_bytes()
            selected.write_bytes(selection(raw, [json.loads(raw)["matches"][0]["occurrences"][0]]))
            run("propose_glossary_edits.py", source, lexicon, review_path, selected, proposal)
            self.assertFalse(out.exists())
            run("editorial_proposal.py", "approve", source, proposal, out)
            self.assertEqual(out.read_bytes(), b"Word new\r\n\r\nLeave old.\n")
            self.assertEqual(source.read_bytes(), manuscript)
