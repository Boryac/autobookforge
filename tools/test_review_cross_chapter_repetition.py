from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from review_cross_chapter_repetition import MAX_FINDINGS, MAX_LOCATIONS, SCHEMA, inspect_cross_chapter


REPEATED = "请访问来源页面查看下一回合。"
NORMAL_REFRAIN = "远处的灯又亮起来了，等我回来。"
POETRY = "潮声尽处灯微白，仍听桥旁钟没有停。"
CODE = "literal code never counts as a repeated manuscript line"
FORMULA = "f(x) = x^2 + x + 1"
CONTROL = "这条有不可见格式字符\u2060，不计入候选。"
HEADS = ("第一章 河岸", "第二章 回廊", "第三章 窗边")


def make_fixture():
    lines = [REPEATED, "卷首另有材料，不被章内计数。"]
    headings = []
    protected = []
    for number, heading in enumerate(HEADS, 1):
        headings.append({"line": len(lines) + 1, "heading": heading})
        lines.append(heading)
        lines.extend(f"第 {number} 份笔录的第 {part} 行保留不同文字与定位。" for part in range(1, 96))
        lines.extend((REPEATED, NORMAL_REFRAIN, "资料来源：本地手稿馆的纸质原件。",
                      "记录员：“此处是经原稿明确的对话。”", CONTROL, "[[PUBLISHER_BREAK]]"))
        if number <= 2:
            lines.append(REPEATED)
        lines.append(REPEATED + " " * number)
        lines.append(POETRY)
        protected.append({"start_line": len(lines), "end_line": len(lines), "kind": "poetry"})
        lines.extend(("  ```example", CODE, "第八章 这是代码样例，不是实际章节", "  ```",
                      "$$", FORMULA, "$$"))
        lines.append("")
    raw = b"\xef\xbb\xbf" + "\r\n".join(lines).encode("utf-8")
    return raw, {"schema": SCHEMA, "source_sha256": sha256(raw).hexdigest(),
                 "chapters": headings, "protected_ranges": protected}


def sidecar(scope):
    return json.dumps(scope, ensure_ascii=False).encode("utf-8")


def make_numbering_fixture():
    exact = "跨卷的书页原句。\r\n仍保留两处空格  \r\n"
    entries = [
        ("第一章 同题", exact),
        ("第3章 同题", "这份同题书稿的字句不同。\r\n"),
        ("第二章 一处转记", "第三个章节没有复用其他章节的正文。\r\n"),
        ("第2章 原样复印", exact),
        ("第1章 次卷新起", exact.replace("\r\n", "\n")),
        ("第二章 次卷续", "无关正文。\r\n"),
    ]
    pieces, heads, rows = [], [], 0
    for index, (heading, body) in enumerate(entries):
        if index in (0, 4):
            volume = ("第一卷 上编" if index == 0 else "第二卷 下编") + "\r\n序文没有归到上一卷正文。\r\n"
            pieces.append(volume)
            rows += volume.count("\n")
        heads.append({"line": rows + 1, "heading": heading})
        part = heading + "\r\n" + body
        pieces.append(part)
        rows += part.count("\n")
    raw = ("\ufeff" + "".join(pieces)).encode()
    return raw, {"schema": SCHEMA, "source_sha256": sha256(raw).hexdigest(),
                 "chapters": heads, "protected_ranges": []}, exact.encode()


class CrossChapterRepetitionTest(unittest.TestCase):
    def test_exact_scope_literal_frequency_and_unicode_byte_coordinates(self):
        raw, scope = make_fixture()
        report = inspect_cross_chapter(raw, sidecar(scope))
        self.assertEqual(len(report["chapters"]), 3)
        self.assertGreater(report["protected_line_count"], 12)
        self.assertFalse(report["findings_truncated"])
        self.assertEqual(len(report["findings"]), 2)
        source = raw.decode("utf-8-sig")
        groups = list(zip(report["findings"], (REPEATED, NORMAL_REFRAIN), (5, 3)))
        for finding, expected, count in groups:
            self.assertEqual(finding["occurrence_count"], count)
            self.assertEqual(finding["chapter_count"], 3)
            self.assertEqual(finding["line_sha256"], sha256(expected.encode()).hexdigest())
            self.assertEqual({pos["chapter_ordinal"] for pos in finding["locations"]}, {1, 2, 3})
            for pos in finding["locations"]:
                self.assertEqual(source[pos["start"]:pos["end"]], expected)
                self.assertEqual(raw[pos["byte_start"]:pos["byte_end"]], expected.encode())
                self.assertEqual(source.count("\n", 0, pos["start"]) + 1, pos["line"])
        self.assertEqual(raw[report["chapters"][0]["byte_start"]:report["chapters"][0]["byte_end"]].decode(), HEADS[0])
        for prose in (REPEATED, NORMAL_REFRAIN, POETRY, CODE, FORMULA, CONTROL, *HEADS):
            self.assertNotIn(prose, json.dumps(report, ensure_ascii=False))
        self.assertIn("not_an_advertisement", report["disposition"])

    def test_location_and_finding_caps_preserve_chapter_count_and_flag_truncation(self):
        line_samples = [f"同一行候选的编号是二零二六年见证样例 {i}。" for i in range(MAX_FINDINGS + 4)]
        lines = [HEADS[0], *([REPEATED] * (MAX_LOCATIONS + 4)), *line_samples,
                 HEADS[1], REPEATED, *line_samples, HEADS[2], REPEATED, *line_samples]
        raw = "\n".join(lines).encode()
        declared = {"schema": SCHEMA, "source_sha256": sha256(raw).hexdigest(),
                    "chapters": [{"line": lines.index(h) + 1, "heading": h} for h in HEADS], "protected_ranges": []}
        result = inspect_cross_chapter(raw, sidecar(declared))
        self.assertTrue(result["findings_truncated"])
        self.assertEqual(len(result["findings"]), MAX_FINDINGS)
        first = result["findings"][0]
        self.assertTrue(first["locations_truncated"])
        self.assertEqual(first["occurrence_count"], MAX_LOCATIONS + 6)
        self.assertEqual(len(first["locations"]), MAX_LOCATIONS)
        self.assertEqual({item["chapter_ordinal"] for item in first["locations"]}, {1, 2, 3})

    def test_refuses_stale_missing_heading_and_unbounded_source(self):
        raw, scope = make_fixture()
        invalid = [scope | {"source_sha256": "0" * 64},
                   scope | {"chapters": scope["chapters"][1:]},
                   scope | {"chapters": [{"line": 2, "heading": HEADS[0]}, *scope["chapters"][1:]]},
                   scope | {"protected_ranges": [{"start_line": scope["chapters"][0]["line"],
                                                  "end_line": scope["chapters"][0]["line"], "kind": "poetry"}]}]
        for bad in invalid:
            with self.subTest(scope=bad), self.assertRaises(ValueError):
                inspect_cross_chapter(raw, sidecar(bad))
        with self.assertRaisesRegex(ValueError, "source line"):
            inspect_cross_chapter(b"\n" * 20_000, sidecar(scope))
        with self.assertRaisesRegex(ValueError, "scope manifest size"):
            inspect_cross_chapter(raw, b"x" * (32 * 1024 + 1))

    def test_exact_bodies_scope_volume_and_confirmed_chinese_arabic_numbering(self):
        raw, scope, exact = make_numbering_fixture()
        report = inspect_cross_chapter(raw, sidecar(scope))
        duplicate, = report["duplicate_chapters"]["findings"]
        self.assertEqual(duplicate["body_sha256"], sha256(exact).hexdigest())
        self.assertEqual(duplicate["body_byte_count"], len(exact))
        self.assertEqual(duplicate["chapter_count"], 2)
        self.assertEqual([chapter["chapter_ordinal"] for chapter in duplicate["chapters"]], [1, 4])
        self.assertEqual([chapter["original_heading"] for chapter in duplicate["chapters"]],
                         ["第一章 同题", "第2章 原样复印"])
        for chapter in duplicate["chapters"]:
            bounds = chapter["body"]
            self.assertEqual(raw[bounds["byte_start"]:bounds["byte_end"]], exact)
            label = chapter["heading"]
            self.assertEqual(raw[label["byte_start"]:label["byte_end"]].decode(), chapter["original_heading"])
        # Identical title with a different body and identical content with LF
        # instead of CRLF are not conflated with an exact original byte copy.
        self.assertEqual([chapter["title"] for chapter in duplicate["chapters"]], ["同题", "原样复印"])
        numbering = report["confirmed_numbering"]
        self.assertEqual(numbering["compared_scopes"], 2)
        self.assertEqual(numbering["held_scopes"], [])
        self.assertEqual([finding["code"] for finding in numbering["findings"]],
                         ["observed_forward_jump", "backward_number", "duplicate_number"])
        self.assertEqual([finding["current"]["chapter_ordinal"] for finding in numbering["findings"]], [2, 3, 4])
        self.assertEqual(numbering["findings"][0]["labels_skipped_in_this_transition"], 1)
        self.assertEqual([finding["current"]["printed_number"] for finding in numbering["findings"]], [3, 2, 2])

    def test_holds_mixed_number_families_or_unnumbered_confirmed_heading(self):
        for second, reason in (("Chapter 4 Other", "mixed_confirmed_numbering_families"),
                               ("海岸之歌", "unparsed_confirmed_chapter_number")):
            with self.subTest(second=second):
                headers = ["第一章 河岸", second]
                text = [headers[0], "某页正文。", headers[1], "某页正文。"]
                raw = ("\n".join(text) + "\n").encode()
                scope = {"schema": SCHEMA, "source_sha256": sha256(raw).hexdigest(), "protected_ranges": [],
                         "chapters": [{"line": index * 2 + 1, "heading": header} for index, header in enumerate(headers)]}
                report = inspect_cross_chapter(raw, sidecar(scope))
                numbering = report["confirmed_numbering"]
                self.assertEqual(numbering["compared_scopes"], 0)
                self.assertEqual(numbering["findings"], [])
                self.assertEqual(numbering["held_scopes"][0]["reason"], reason)
                self.assertEqual(report["duplicate_chapters"]["findings"][0]["chapter_count"], 2)

    def test_real_cli_report_source_unchanged_and_existing_report_not_replaced(self):
        raw, scope = make_fixture()
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source, manifest, report = (root / name for name in ("source.txt", "scope.json", "review.json"))
            source.write_bytes(raw)
            manifest.write_bytes(sidecar(scope))
            tool = Path(__file__).with_name("review_cross_chapter_repetition.py")
            arguments = [sys.executable, "-X", "utf8", "-B", str(tool), str(source), str(manifest), str(report)]
            before = source.stat().st_mtime_ns
            result = subprocess.run(arguments, capture_output=True, check=False)
            self.assertEqual(result.returncode, 0, result.stderr)
            prior_report = report.read_bytes()
            self.assertEqual(json.loads(prior_report), inspect_cross_chapter(raw, sidecar(scope)))
            self.assertNotEqual(subprocess.run(arguments, capture_output=True, check=False).returncode, 0)
            self.assertEqual(report.read_bytes(), prior_report)
            self.assertEqual(source.read_bytes(), raw)
            self.assertEqual(source.stat().st_mtime_ns, before)
