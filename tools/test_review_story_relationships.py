from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from review_story_relationships import SCHEMA, review

LINE = "岚将钥匙托付给舟。"
SOURCE = ("\ufeff\U0001f331 序\r\n\r\n" + LINE + "\r\n未列人物也出现。").encode()
EDGE = {"id": "key", "from": "lan", "to": "zhou", "label": "受托", "cue": "托付给", "line": LINE}
ENTITIES = [{"id": "lan", "name": "岚"}, {"id": "zhou", "name": "舟"}]


def manifest(source=SOURCE, edges=(EDGE,), entities=ENTITIES):
    return json.dumps({"schema": SCHEMA, "source_sha256": sha256(source).hexdigest(),
                       "entities": entities, "relationships": list(edges)}, ensure_ascii=False).encode()


class StoryRelationshipReview(unittest.TestCase):
    def test_real_cli_preserves_unicode_spans_no_inference_and_no_clobber(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            source, sidecar, report = (root / name for name in ("story.txt", "declared.json", "review.json"))
            source.write_bytes(SOURCE)
            sidecar.write_bytes(manifest())
            command = [sys.executable, "-B", str(Path(__file__).with_name("review_story_relationships.py")),
                       str(source), str(sidecar), str(report)]
            subprocess.run(command, check=True, capture_output=True)
            data = json.loads(report.read_bytes())
            observed, = data["relationships"]
            self.assertEqual(observed["author_label"], "受托")
            self.assertEqual(observed["source"]["line"], 3)
            decoded = SOURCE.decode("utf-8-sig")
            for role, expected in {"from": "岚", "to": "舟", "cue": "托付给"}.items():
                span = observed["source"]["spans"][role]
                self.assertEqual(decoded[span["start"]:span["end"]], expected)
            self.assertEqual(source.read_bytes(), SOURCE)
            previous = report.read_bytes()
            self.assertNotEqual(subprocess.run(command, capture_output=True).returncode, 0)
            self.assertEqual(report.read_bytes(), previous)

    def test_refuses_changed_source_and_absent_or_repeated_evidence(self):
        repeated = SOURCE + ("\n" + LINE).encode()
        for source, sidecar, why in (
            (SOURCE + b"!", manifest(), "exact current manuscript"),
            (SOURCE, manifest(edges=(dict(EDGE, line="不存在"),)), "missing or ambiguous"),
            (repeated, manifest(repeated), "missing or ambiguous"),
        ):
            with self.subTest(why=why), self.assertRaisesRegex(ValueError, why):
                review(source, sidecar)

    def test_does_not_guess_repeated_mentions_overlaps_or_unknown_ids(self):
        repeat = "岚将钥匙托付给舟。舟默然。".encode()
        for source, selection in (
            (repeat, manifest(repeat, (dict(EDGE, line=repeat.decode()),))),
            (SOURCE, manifest(edges=(dict(EDGE, cue="给舟"),))),
            (SOURCE, manifest(edges=(dict(EDGE, to="missing"),))),
            (SOURCE, manifest(edges=(EDGE, EDGE))),
        ):
            with self.assertRaises(ValueError):
                review(source, selection)
