from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from review_adjacent_sentences import MAX_FINDINGS, MAX_LOCATIONS, inspect_adjacent_sentences
from review_cross_chapter_repetition import SCHEMA


A = "清晨众人走到了旧码头。"
B = "河边有一只待修的木船！"
C = "记录员还在水边等候。"


def fixture(first, second=None, *, protect=(), prefix=()):
    second = second if second is not None else [C + C]
    leading = list(prefix) + ["此处是卷首未选书稿。"]
    heads = [{"line": len(leading) + 1, "heading": "第一章 渡口"},
             {"line": len(leading) + len(first) + 2, "heading": "第二章 水门"}]
    rows = leading + [heads[0]["heading"], *first, heads[1]["heading"], *second]
    raw = ("\ufeff" + "\r\n".join(rows) + "\r\n").encode("utf-8")
    payload = {"schema": SCHEMA, "source_sha256": sha256(raw).hexdigest(), "chapters": heads,
               "protected_ranges": [{"kind": "poetry", "start_line": heads[0]["line"] + position,
                                     "end_line": heads[0]["line"] + position} for position in protect]}
    return raw, (json.dumps(payload, ensure_ascii=False) + "\n").encode()


def rich_fixture():
    first = [
        "　" + A + "　" + A + A,
        A + C + A, A, A,                          # nonadjacent and across lines
        A + A[:-1], A + "清晨众人走到了旧 码头。",    # unterminated or not byte identical
        "“作者说下面原样照录。", A + A, "正文到此。”",  # quoted multiline
        "记录员：" + A + A, "《校本辑录》" + A + A,
        "> " + A + A, "引文：" + A + A,
        A + A + "https://example.org/folio 说明。", "archive.example.org " + A + A,
        B + B,                                   # author declares this a protected poem row
        "```text", A + A, "第九章 是示例而不是章名", "```",
        "$$", A + A, "$$",
        "诗曰：", A + A, "",
        B + " " + B,                             # independent genuine second repeat group
    ]
    return fixture(first, protect=(first.index(B + B) + 1,))


class AdjacentSentenceReviewTest(unittest.TestCase):
    def test_exact_same_row_literals_only_with_quote_verse_and_url_exclusions(self):
        raw, declared = rich_fixture()
        report = inspect_adjacent_sentences(raw, declared, [1])
        self.assertEqual(report["selected_chapters"], [1])
        self.assertEqual(report["total_groups"], 2)
        self.assertEqual(report["state"], "checked_narrow_policy")
        self.assertEqual(report["inspection_counts"]["protected_scope_lines"], 8)
        self.assertGreaterEqual(report["inspection_counts"]["literal_or_ambiguous_lines"], 9)
        source = raw.decode("utf-8-sig")
        for item, expected, count in zip(report["findings"], (A, B), (3, 2)):
            self.assertEqual(item["chapter_ordinal"], 1)
            self.assertEqual(item["sentence_sha256"], sha256(expected.encode()).hexdigest())
            self.assertEqual(item["occurrences"], count)
            self.assertEqual(len({where["line"] for where in item["locations"]}), 1)
            for where in item["locations"]:
                self.assertEqual(source[where["start"]:where["end"]], expected)
                self.assertEqual(raw[where["byte_start"]:where["byte_end"]], expected.encode())
                self.assertEqual(source.count("\n", 0, where["start"]) + 1, where["line"])
        rendered = json.dumps(report, ensure_ascii=False)
        self.assertNotIn(A, rendered)
        self.assertNotIn(B, rendered)
        self.assertNotIn(C, rendered)
        control = inspect_adjacent_sentences(raw, declared, [2])
        self.assertEqual(control["findings"][0]["sentence_sha256"], sha256(C.encode()).hexdigest())

    def test_unselected_quote_opening_still_holds_following_quote_content(self):
        raw, declared = fixture(["“第一章是上一段引语。"], [A + A, "尾注收引。”", B + B])
        checked = inspect_adjacent_sentences(raw, declared, [2])
        self.assertEqual(checked["total_groups"], 1)
        self.assertEqual(checked["findings"][0]["sentence_sha256"], sha256(B.encode()).hexdigest())

    def test_reports_truncation_location_limits_and_unchecked_overlong_lines(self):
        first = [A * (MAX_LOCATIONS + 2), "山" * 2401 + "。"] + [B + B] * (MAX_FINDINGS + 4)
        raw, declared = fixture(first)
        report = inspect_adjacent_sentences(raw, declared, [1])
        self.assertTrue(report["findings_truncated"])
        self.assertEqual(len(report["findings"]), MAX_FINDINGS)
        self.assertEqual(report["total_groups"], MAX_FINDINGS + 5)
        self.assertEqual(report["state"], "review_with_unchecked_lines")
        self.assertEqual(report["inspection_counts"]["overlong_lines_not_checked"], 1)
        run = report["findings"][0]
        self.assertEqual(run["occurrences"], MAX_LOCATIONS + 2)
        self.assertTrue(run["locations_truncated"])
        self.assertEqual(len(run["locations"]), MAX_LOCATIONS)

    def test_near_size_limit_retains_exact_offsets_and_multiline_quote_context(self):
        raw, declared = fixture(["山" * 1_250_000 + "“", A + A, "尾注收引。”", B + B])
        self.assertTrue(3_750_000 < len(raw) < 4 * 1024 * 1024)
        result = inspect_adjacent_sentences(raw, declared, [1])
        self.assertEqual(result["state"], "review_with_unchecked_lines")
        self.assertEqual(result["inspection_counts"]["overlong_lines_not_checked"], 1)
        self.assertEqual(result["total_groups"], 1)
        found, = result["findings"]
        self.assertEqual(found["sentence_sha256"], sha256(B.encode()).hexdigest())
        self.assertEqual(found["locations"][0]["byte_start"], raw.index(B.encode()))
        for where in found["locations"]:
            self.assertEqual(raw[where["byte_start"]:where["byte_end"]], B.encode())

    def test_holds_stale_source_or_missing_heading_and_actual_cli_never_overwrites(self):
        raw, declared = rich_fixture()
        with self.assertRaisesRegex(ValueError, "exact current source"):
            inspect_adjacent_sentences(raw + b"x", declared, [1])
        with self.assertRaisesRegex(ValueError, "unconfirmed chapter"):
            inspect_adjacent_sentences(raw, declared, [3])
        data = json.loads(declared)
        data["chapters"][1]["heading"] = "第二章 修改后的文字"
        with self.assertRaisesRegex(ValueError, "exact ordered physical source lines"):
            inspect_adjacent_sentences(raw, json.dumps(data).encode(), [1])
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            src, scope, out = (root / n for n in ("source.txt", "scope.json", "review.json"))
            src.write_bytes(raw)
            scope.write_bytes(declared)
            stamp = src.stat().st_mtime_ns
            tool = Path(__file__).with_name("review_adjacent_sentences.py")
            cmd = [sys.executable, "-X", "utf8", "-B", str(tool), str(src), str(scope), str(out), "--chapter", "1"]
            subprocess.run(cmd, check=True, capture_output=True)
            original_report = out.read_bytes()
            self.assertEqual(json.loads(original_report), inspect_adjacent_sentences(raw, declared, [1]))
            self.assertNotEqual(subprocess.run(cmd, capture_output=True).returncode, 0)
            self.assertEqual(out.read_bytes(), original_report)
            self.assertEqual(src.read_bytes(), raw)
            self.assertEqual(src.stat().st_mtime_ns, stamp)
