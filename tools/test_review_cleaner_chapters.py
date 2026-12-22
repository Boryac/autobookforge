from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from review_cleaner_chapters import (
    BOOK_MAX_BYTES, BOOK_MAX_LINES, CHAPTER_MAX_BYTES, CHAPTER_MAX_LINES, inspect_selected_chapters,
)
from review_cleaner_fidelity import evaluate
from review_cross_chapter_repetition import SCHEMA, inspect_cross_chapter


def make_book(bodies, *, bom=True):
    labels = ["第一章 河岸", "第二章 未选", "第三章 回廊", "第四章 带保护", "第五章 尾声"]
    parts, headings, line = [], [], 1
    for heading, body in zip(labels, bodies):
        headings.append({"line": line, "heading": heading})
        chapter = heading + "\r\n" + body
        parts.append(chapter)
        line += chapter.count("\n")
    raw = (("\ufeff" if bom else "") + "".join(parts)).encode("utf-8")
    return raw, {"schema": SCHEMA, "source_sha256": sha256(raw).hexdigest(),
                 "chapters": headings, "protected_ranges": []}


def manifest(scope):
    return json.dumps(scope, ensure_ascii=False).encode("utf-8")


class SelectedChapterCleanerTest(unittest.TestCase):
    def test_two_million_characters_selected_only_with_real_alignment_and_boundaries(self):
        repeated = "这句话在不同章节出现，不会被当作同一个身份。\r\n"
        large = ("云" * 1000 + "\r\n") * 2000
        raw, scope = make_book([repeated + "此处  有两个空格。\r\n" + repeated,
                                large,
                                repeated + "第二段是另一处标题以下的正文。\r\n"])
        self.assertGreater(len(raw.decode("utf-8-sig")), 2_000_000)
        self.assertLess(len(raw), BOOK_MAX_BYTES)
        with self.assertRaisesRegex(ValueError, "source must"):
            inspect_cross_chapter(raw, manifest(scope))  # existing small-review ceiling did not change
        result = inspect_selected_chapters(raw, manifest(scope), "novel.txt", [3, 1], normalize_spaces=True)
        self.assertEqual(result["selected_chapters"], [1, 3])
        self.assertEqual(result["confirmed_chapter_count"], 3)
        self.assertEqual(result["aggregate_state"], "selected_review")
        self.assertFalse(result["whole_book_reviewed"])
        self.assertFalse(result["publication_approved"])
        self.assertFalse(result["candidate_files_written"])
        self.assertFalse(result["composition_or_merge_performed"])
        self.assertEqual([entry["chapter_ordinal"] for entry in result["chapters"]], [1, 3])
        text = raw.decode("utf-8-sig")
        for entry in result["chapters"]:
            span = entry["source"]
            sliced = raw[span["byte_start"]:span["byte_end"]]
            self.assertEqual(sliced.decode(), text[span["start"]:span["end"]])
            self.assertEqual(text[:span["start"]].count("\n") + 1, span["first_line"])
            self.assertEqual(sha256(sliced).hexdigest(), entry["source_sha256"])
            self.assertTrue(sliced.decode().startswith(scope["chapters"][entry["chapter_ordinal"] - 1]["heading"]))
            self.assertNotIn("未选", sliced.decode())
            nested, draft = evaluate(sliced, "novel.txt", normalize_spaces=True)
            self.assertEqual(entry["fidelity_report"], nested)
            self.assertEqual(entry["draft_utf8_sha256"], sha256(draft).hexdigest())
            evidence = (json.dumps(nested, ensure_ascii=True, indent=2) + "\n").encode()
            self.assertEqual(entry["fidelity_report_sha256"], sha256(evidence).hexdigest())
        self.assertEqual(result["chapters"][0]["source"]["byte_start"], 3)

    def test_individual_holds_expose_budget_protection_and_no_candidate_hash(self):
        raw, scope = make_book(["这里是明确正文。\r\n",
                                "春" * (CHAPTER_MAX_BYTES // 3 + 100) + "\r\n",
                                "另一行。\r\n" * CHAPTER_MAX_LINES,
                                "诗行应按作者选择保留。\r\n"])
        protected_line = scope["chapters"][3]["line"] + 1
        scope["protected_ranges"].append({"kind": "poetry", "start_line": protected_line, "end_line": protected_line})
        result = inspect_selected_chapters(raw, manifest(scope), "book.txt", [1, 2, 3, 4])
        self.assertEqual(result["aggregate_state"], "selected_review_with_holds")
        self.assertEqual(result["held_chapters"], 3)
        self.assertEqual(result["chapters"][0]["state"], "reviewed")
        self.assertEqual([entry["reason"] for entry in result["chapters"][1:]],
                         ["chapter_byte_budget", "chapter_line_budget", "authored_protected_ranges_not_supported_by_cleaner"])
        for entry in result["chapters"][1:]:
            self.assertEqual(entry["state"], "held")
            self.assertNotIn("draft_utf8_sha256", entry)
            self.assertNotIn("fidelity_report_sha256", entry)
        self.assertFalse(result["whole_book_reviewed"])

    def test_refuses_ambiguous_stale_invalid_selection_or_source_limits(self):
        raw, scope = make_book(["第一处正文。\r\n", "第二处正文。\r\n", "第三处正文。\r\n"])
        bad = scope | {"chapters": scope["chapters"][::2]}
        with self.assertRaisesRegex(ValueError, "not confirmed"):
            inspect_selected_chapters(raw, manifest(bad), "book.txt", [1])
        with self.assertRaisesRegex(ValueError, "exact current source"):
            inspect_selected_chapters(raw + b"\r\n", manifest(scope), "book.txt", [1])
        for selected in ([], [True], [1, 1], [4], list(range(1, 10))):
            with self.subTest(selected=selected), self.assertRaises(ValueError):
                inspect_selected_chapters(raw, manifest(scope), "book.txt", selected)
        with self.assertRaisesRegex(ValueError, "source line budget"):
            inspect_selected_chapters(b"\n" * BOOK_MAX_LINES, manifest(scope), "book.txt", [1])
        with self.assertRaisesRegex(ValueError, "source must"):
            inspect_selected_chapters(b"x" * (BOOK_MAX_BYTES + 1), manifest(scope), "book.txt", [1])

    def test_actual_cli_only_evidence_and_does_not_overwrite(self):
        raw, scope = make_book(["保留  空格。\r\n", "正文二。\r\n", "正文三。\r\n"])
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source, pin, report = (root / name for name in ("book.txt", "scope.json", "review.json"))
            source.write_bytes(raw)
            pin.write_bytes(manifest(scope))
            stamp = source.stat().st_mtime_ns
            tool = Path(__file__).with_name("review_cleaner_chapters.py")
            command = [sys.executable, "-X", "utf8", "-B", str(tool), str(source), str(pin), str(report),
                       "--chapter", "3", "--chapter", "1", "--profile", "no-ad-rules", "--normalize-spaces"]
            child = subprocess.run(command, capture_output=True, check=False)
            self.assertEqual(child.returncode, 0, child.stderr)
            saved = report.read_bytes()
            self.assertEqual(json.loads(saved)["selected_chapters"], [1, 3])
            self.assertNotEqual(subprocess.run(command, capture_output=True, check=False).returncode, 0)
            self.assertEqual(report.read_bytes(), saved)
            self.assertEqual(source.read_bytes(), raw)
            self.assertEqual(source.stat().st_mtime_ns, stamp)
            self.assertEqual({path.name for path in root.iterdir()}, {"book.txt", "scope.json", "review.json"})

    def test_long_book_only_selected_cleanup_keeps_original_feff_inside_auto_literals(self):
        ad = "更多精彩 http://ads.example.org"
        code = "~~~text\r\n例\ufeff子  \r\n" + ad + "\r\n~~~"
        math = "$$\r\nx\ufeff² + y  \r\n$$"
        picked = "\r\n\r\n".join(("真实段落。", code, math, ad, "保留的尾段。")) + "\r\n"
        untouched = ("山" * 1000 + "\r\n") * 2001
        raw, scope = make_book([picked, untouched])
        self.assertGreater(len(raw.decode("utf-8-sig")), 2_000_000)
        result = inspect_selected_chapters(raw, manifest(scope), "literal.txt", [1], remove_ads=True,
                                           normalize_spaces=True, smart_linebreak=True)
        one, = result["chapters"]
        self.assertEqual(one["state"], "reviewed")
        self.assertFalse(result["candidate_files_written"])
        window = one["source"]
        exact = raw[window["byte_start"]:window["byte_end"]]
        self.assertEqual(window["byte_start"], 3)
        self.assertEqual(sha256(exact).hexdigest(), one["source_sha256"])
        nested, draft = evaluate(exact, "literal.txt", remove_ads=True, normalize_spaces=True, smart_linebreak=True)
        self.assertEqual(nested, one["fidelity_report"])
        self.assertEqual(nested["production_cleaner_stats"]["ads_removed"], 1)
        self.assertEqual(sha256(draft).hexdigest(), one["draft_utf8_sha256"])
        self.assertIn(code.replace("\r\n", "\n").encode(), draft)
        self.assertIn(math.replace("\r\n", "\n").encode(), draft)
        self.assertEqual(draft.count(ad.encode()), 1)
        self.assertTrue(raw[window["byte_end"]:].decode().startswith(scope["chapters"][1]["heading"]))
