from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from review_repeated_paragraphs import SCHEMA, inspect


def book(*lines):
    return ("\ufeff" + "\r\n\r\n".join(lines) + "\r\n").encode()


def scope(raw, chapters):
    return json.dumps({"schema": SCHEMA, "source_sha256": sha256(raw).hexdigest(), "chapters": chapters}).encode()


class RepeatedParagraphs(unittest.TestCase):
    def test_real_cli_exact_chapter_span_with_bom_crlf_and_no_clobber(self):
        one = "🌱 第一段\r\n第二行。"
        two = "后一段。"
        raw = book("第一章 门", one, two, one, two, one, two, "故事至此暂告一段落。", "第二章 路", "忽略", "略过", "忽略", "略过")
        with tempfile.TemporaryDirectory() as td:
            src, spec, output = (Path(td) / n for n in ("book.txt", "scope.json", "result.json"))
            src.write_bytes(raw)
            spec.write_bytes(scope(raw, [1]))
            cli = [sys.executable, "-B", str(Path(__file__).with_name("review_repeated_paragraphs.py")),
                   str(src), str(spec), str(output)]
            subprocess.run(cli, check=True, capture_output=True)
            saved = output.read_bytes()
            data = json.loads(saved)
            finding, = data["findings"]
            self.assertEqual(data["source_sha256"], sha256(raw).hexdigest())
            self.assertEqual(finding["chapter_ordinal"], 1)
            self.assertEqual((finding["paragraphs_per_copy"], finding["copies"]), (2, 3))
            decoded = raw.decode("utf-8-sig")
            for key, expected in (("first_copy", [one, two]), ("run", [one, two] * 3)):
                span = finding[key]
                self.assertEqual(decoded[span["start"]:span["end"]], "\r\n\r\n".join(expected))
            self.assertEqual(src.read_bytes(), raw)
            self.assertNotEqual(subprocess.run(cli, capture_output=True).returncode, 0)
            self.assertEqual(output.read_bytes(), saved)

    def test_near_matches_single_repetition_and_chapter_boundaries_not_flagged(self):
        raw = book("Chapter 1 Start", "same", "same", "same", "same", "one", "two", "one", "two ",
                   "Chapter 2 Next", "one", "two")
        self.assertEqual(inspect(raw, scope(raw, [1, 2]))["findings"], [])

    def test_initial_identical_paragraph_pair_can_be_part_of_larger_block(self):
        raw = book("Chapter 1 Start", "same", "same", "different", "same", "same", "different")
        finding, = inspect(raw, scope(raw, [1]))["findings"]
        self.assertEqual((finding["paragraphs_per_copy"], finding["copies"]), (3, 2))

    def test_stale_ambiguous_and_cap(self):
        raw = book("第一章 门", "甲", "乙", "甲", "乙")
        with self.assertRaisesRegex(ValueError, "exact current"):
            inspect(raw + b"x", scope(raw, [1]))
        bad = book("第一章 门", "第二章 路", "第二章 重")
        with self.assertRaisesRegex(ValueError, "unambiguous"):
            inspect(bad, scope(bad, [1]))
        blocks = [f"p{n}{letter}" for n in range(33) for letter in "abab"]
        bounded = book("Chapter 1 Start", *blocks)
        result = inspect(bounded, scope(bounded, [1]))
        self.assertEqual(len(result["findings"]), 32)
        self.assertTrue(result["truncated"])
