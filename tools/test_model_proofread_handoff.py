from hashlib import sha256
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from editorial_proposal import main as approve_cli
from propose_model_proofread_edits import SCHEMA, inspect_review, main as propose_cli, propose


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

    def test_protected_source_rows_are_not_eligible_even_for_an_exactly_pinned_model_review(self):
        for template, paragraph in (
            ("第一章\n\n~~~txt\n代码中危笑。\n~~~\n", 3),
            ("第一章\n\n引用：原句危笑。\n", 2),
            ("第一章\n\n他说：那人危笑。\n", 2),
            ("第一章\n\n项目主页：https://example.invalid/危笑\n", 2),
            ("第一章 危笑\n\n安全正文。\n", 1),
            ("# 安全标题\n\n> 字面引录危笑。\n", 2),
        ):
            with self.subTest(template=template):
                source = template.encode()
                candidate = review(source, [dict(ITEMS[0], paragraph=paragraph)])
                with self.assertRaises(ValueError):
                    propose(source, candidate, sha256(candidate).hexdigest(), [20])

    def test_inspect_cli_exposes_only_exact_pinned_byte_spans_and_never_a_patch(self):
        raw = "\ufeff标题\r\n\r\n𠮷看见危笑。\r\n".encode()
        candidate = review(raw, [ITEMS[0]])
        pin = sha256(candidate).hexdigest()
        result = inspect_review(raw, candidate, pin)
        where, = result["locations"]
        expected = raw.index("危笑".encode())
        self.assertEqual(where, {"id": 20, "physical_line": 3, "paragraph": 2,
                                 "start_byte": expected, "end_byte": expected + len("危笑".encode())})
        self.assertEqual(raw[where["start_byte"]:where["end_byte"]].decode(), "危笑")
        self.assertEqual(result["source_sha256"], sha256(raw).hexdigest())
        self.assertEqual(result["review_sha256"], pin)
        self.assertEqual(result["state"], "review_only_no_edits")
        for source, model_review, selected_pin in ((raw+b"\n", candidate, pin),
                                                  (raw, candidate+b"\n", pin)):
            with self.assertRaises(ValueError):
                inspect_review(source, model_review, selected_pin)

        with TemporaryDirectory() as temp:
            p = Path(temp)
            source, model_review, out = p/"source.txt", p/"model-review.json", p/"locators.json"
            source.write_bytes(raw)
            model_review.write_bytes(candidate)
            cli = Path(__file__).with_name("propose_model_proofread_edits.py")
            argv = [sys.executable, "-B", str(cli), str(source), str(model_review), str(out),
                    "--review-sha256", pin, "--inspect"]
            run = subprocess.run(argv, capture_output=True, timeout=15)
            self.assertEqual(run.returncode, 0, run.stderr)
            written = out.read_bytes()
            self.assertEqual(json.loads(written), result)
            for token in ("危笑", "微笑", "𠮷看见", str(source), str(model_review)):
                self.assertNotIn(token, written.decode())
            self.assertEqual(subprocess.run(argv, capture_output=True, timeout=15).returncode, 1)
            self.assertEqual(source.read_bytes(), raw)
            self.assertEqual(model_review.read_bytes(), candidate)
            self.assertEqual(out.read_bytes(), written)
