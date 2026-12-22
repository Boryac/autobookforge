from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from editorial_proposal import main as approve_cli
from propose_model_proofread_edits import SCHEMA, main as propose_cli, propose


def encode(data):
    return json.dumps(data, ensure_ascii=True).encode()


SOURCE = "\ufeff海湾记\r\n\r\n晨雾里有危笑。\r\n潮声中的海稿。\r\n".encode()
ITEMS = [
    {"id": 20, "paragraph": 2, "original": "危笑", "replacement": "微笑"},
    {"id": 41, "paragraph": 3, "original": "海稿", "replacement": "海岛"},
]


def review(source=SOURCE, items=ITEMS):
    return encode({"schema": SCHEMA, "source_sha256": sha256(source).hexdigest(), "suggestions": items})


class ModelProofreadHandoffTests(unittest.TestCase):
    def test_real_separate_cli_proposal_and_author_approval(self):
        with TemporaryDirectory() as temp:
            p = Path(temp)
            source, report, preview, revised = (p / n for n in ("book.txt", "review.json", "preview.json", "revised.txt"))
            source.write_bytes(SOURCE)
            payload = review()
            report.write_bytes(payload)
            with patch("sys.argv", ["model-handoff", str(source), str(report), str(preview),
                                    "--review-sha256", sha256(payload).hexdigest(), "--select", "20"]):
                self.assertEqual(propose_cli(), 0)
                self.assertEqual(propose_cli(), 1)  # no overwrite
            self.assertFalse(revised.exists())
            self.assertEqual(source.read_bytes(), SOURCE)
            with patch("sys.argv", ["editorial", "approve", str(source), str(preview), str(revised)]):
                self.assertEqual(approve_cli(), 0)
            self.assertEqual(revised.read_bytes(), SOURCE.replace("危笑".encode(), "微笑".encode()))
            self.assertEqual(source.read_bytes(), SOURCE)

    def test_stale_unknown_ambiguous_and_unsafe_are_held(self):
        cases = [
            (SOURCE + b"x", review(), [20]),
            (SOURCE, review(), [99]),
            (SOURCE, review(), [True]),
            (SOURCE, review(), [20, 20]),
            (SOURCE, review(items=[ITEMS[0], dict(ITEMS[0], id=21)]), [20, 21]),
            (SOURCE, review(items=[dict(ITEMS[0], replacement="微\u202e笑")]), [20]),
            (SOURCE, review(items=[dict(ITEMS[0], replacement="笑" * 41)]), [20]),
            (SOURCE, review(items=[dict(ITEMS[0], paragraph=1)]), [20]),
            (SOURCE, review(items=[dict(ITEMS[0], id=True)]), [20]),
            (SOURCE, review().replace(b'"id": 20', b'"id": 999, "id": 20'), [20]),
        ]
        repeated = SOURCE.replace("危笑".encode(), "危笑危笑".encode())
        cases.append((repeated, review(repeated), [20]))
        for raw, report, selected in cases:
            with self.subTest(selected=selected, report=report):
                with self.assertRaises(ValueError):
                    propose(raw, report, sha256(report).hexdigest(), selected)
        with self.assertRaises(ValueError):
            propose(SOURCE, review(), "0" * 64, [20])
