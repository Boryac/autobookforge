from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from review_chapter_balance import chapter_balance


def source(mid, first="同行者说。", last="夜路很静。"):
    return ("\ufeff第一章 对岸\r\n\r\n" + first + "\r\n\r\n第二章 夜桥\r\n\r\n"
            + mid + "\r\n\r\n第三章 晨钟\r\n\r\n" + last + "\r\n").encode()


def long_paragraphs():
    return ["📚" + word + "灯" * 148 + "。" for word in "甲乙丙丁戊己庚辛"]


class ChapterBalanceTests(unittest.TestCase):
    def test_exact_existing_break_in_one_proven_long_chapter(self):
        parts = long_paragraphs()
        raw = source("\r\n\r\n".join(parts))
        result = chapter_balance(raw)
        self.assertEqual(result["state"], "checked")
        self.assertEqual(result["source_sha256"], sha256(raw).hexdigest())
        self.assertEqual(result["chapter_count"], 3)
        self.assertEqual(len(result["findings"]), 1)
        row = result["findings"][0]
        self.assertEqual((row["chapter_ordinal"], row["printed_chapter_number"]), (2, 2))
        text = raw.decode("utf-8-sig")
        for key, expected in {
            "heading": "第二章 夜桥", "existing_break": "\r\n\r\n", "next_paragraph": parts[4],
            "body": "\r\n\r\n".join(parts),
        }.items():
            span = row[key]
            self.assertEqual(text[span["start"]:span["end"]], expected)
        self.assertEqual(row["rationale"]["left_nonspace_chars"], row["rationale"]["right_nonspace_chars"])

    def test_no_guess_for_balanced_unmarked_or_single_block_sources(self):
        paragraph = "灯" * 160 + "。"
        several = "\n\n".join([paragraph] * 8)
        self.assertEqual(chapter_balance(source(several, several, several))["findings"], [])
        single_block = chapter_balance(source("灯" * 1800 + "。"))
        self.assertEqual((single_block["state"], single_block["findings"]), ("checked", []))
        unmarked = chapter_balance(("山下旧桥\n\n" + several).encode())
        self.assertEqual((unmarked["state"], unmarked["findings"]), ("not_assessed", []))
        skipped_order = source(several).replace("第三章".encode(), "第九章".encode())
        self.assertEqual(chapter_balance(skipped_order)["state"], "not_assessed")

    def test_english_explicit_family_and_mixed_volume_withholding(self):
        mid = "\n\n".join(letter + " light" * 32 + "." for letter in "ABCDEFGH")
        raw = ("Chapter 1. First\n\nShort page.\n\nChapter 2. Middle\n\n" + mid
               + "\n\nChapter 3. Last\n\nShort page.").encode()
        report = chapter_balance(raw)
        self.assertEqual((report["state"], len(report["findings"])), ("checked", 1))
        mixed = "第一卷 浮岸\r\n".encode() + source("\r\n\r\n".join(long_paragraphs()))[3:]
        self.assertEqual(chapter_balance(mixed)["reason"], "mixed_chapter_volume_or_section_markers")

    def test_duplicate_heading_cannot_merge_two_chapters_into_a_false_split_candidate(self):
        parts = long_paragraphs()
        raw = source("\r\n\r\n".join(parts[:4] + ["第二章 又一章"] + parts[4:]))
        report = chapter_balance(raw)
        self.assertEqual(report["state"], "not_assessed")
        self.assertEqual(report["reason"], "requires_one_consecutively_numbered_chapter_family")
        self.assertEqual(report["findings"], [])

    def test_volume_numbering_reset_is_held_not_accidentally_compared(self):
        raw = ("第一卷 起\n\n第一章 甲\n\n短段。\n\n第二章 乙\n\n短段。\n\n"
               "第二卷 续\n\n第一章 丙\n\n短段。\n\n第二章 丁\n\n短段。").encode()
        report = chapter_balance(raw)
        self.assertEqual(report["state"], "not_assessed")
        self.assertEqual(report["reason"], "mixed_chapter_volume_or_section_markers")
        self.assertEqual(report["findings"], [])


    def test_actual_cli_is_read_only_and_refuses_existing_report(self):
        tool = Path(__file__).with_name("review_chapter_balance.py")
        raw = source("\r\n\r\n".join(long_paragraphs()))
        with TemporaryDirectory() as root:
            draft, out = Path(root) / "story.txt", Path(root) / "advice.json"
            draft.write_bytes(raw)
            cmd = [sys.executable, "-X", "utf8", "-B", str(tool), str(draft)]
            done = subprocess.run([*cmd, str(out)], capture_output=True)
            self.assertEqual(done.returncode, 0, done.stderr)
            frozen = out.read_bytes()
            self.assertEqual(len(json.loads(frozen)["findings"]), 1)
            for existing in (draft, out):
                self.assertEqual(subprocess.run([*cmd, str(existing)], capture_output=True).returncode, 1)
            self.assertEqual(draft.read_bytes(), raw)
            self.assertEqual(out.read_bytes(), frozen)
