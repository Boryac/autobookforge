from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from review_structural_numbering import audit


def manuscript(*lines):
    return ("\ufeff" + "\r\n\r\n".join(lines) + "\r\n").encode()


class StructuralNumbering(unittest.TestCase):
    def test_cli_actual_cjk_duplicate_backward_exact_positions_and_legitimate_resets(self):
        raw = manuscript("第一卷 起", "第一章 甲", "第一节 上", "第二節 下", "第二節 重",
                         "第三章 乙", "第一节 新", "第二章 丙", "  第二章 重",
                         "第二卷 续", "第一章 丁", "第一节 新", "第二章 戊")
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            source, output = root / "book.txt", root / "review.json"
            source.write_bytes(raw)
            cli = [sys.executable, "-B", str(Path(__file__).with_name("review_structural_numbering.py")),
                   str(source), str(output)]
            subprocess.run(cli, check=True, capture_output=True)
            saved = output.read_bytes()
            report = json.loads(saved)
            self.assertEqual(report["source_sha256"], sha256(raw).hexdigest())
            self.assertEqual(report["held_scopes"], [])
            self.assertEqual([(entry["level"], entry["code"]) for entry in report["findings"]],
                             [("section", "duplicate_number"), ("chapter", "backward_number"),
                              ("chapter", "duplicate_number")])
            decoded = raw.decode("utf-8-sig")
            for finding in report["findings"]:
                span = finding["current"]["number_span"]
                self.assertEqual(decoded[span["start"]:span["end"]], "二")
            self.assertEqual(source.read_bytes(), raw)
            self.assertNotEqual(subprocess.run(cli, capture_output=True).returncode, 0)
            self.assertEqual(output.read_bytes(), saved)

    def test_holds_mixed_or_mismatched_numbering_and_does_not_infer_sections(self):
        raw = manuscript("第九节 游离", "第一章 甲", "1.1 Entrée", "2.1 Mismatch",
                         "Chapter 2 Other", "（一）通常只是列表")
        report = audit(raw)
        self.assertEqual(report["findings"], [])
        self.assertEqual({scope["reason"] for scope in report["held_scopes"]},
                         {"no_explicit_numbered_parent_chapter", "mixed_numbering_families",
                          "unframed_or_mismatched_dotted_section_prefix"})

    def test_dotted_sections_compare_full_label_and_singletons_not_asserted_clean(self):
        raw = manuscript("Chapter 4 Board", "4.1 Setup", "4.3 Brush", "4.2 Dry", "4.2 Again")
        report = audit(raw)
        self.assertEqual([row["code"] for row in report["findings"]], ["backward_number", "duplicate_number"])
        span = report["findings"][0]["current"]["number_span"]
        self.assertEqual(raw.decode("utf-8-sig")[span["start"]:span["end"]], "4.2")
        self.assertEqual(audit(manuscript("第一章 单一"))["compared_scopes"], 0)
