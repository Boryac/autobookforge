import unittest

from autobookforge.core.cleaner import prepare


class CleanerFinalAssemblyTests(unittest.TestCase):
    def test_exact_existing_report_and_body_after_mixed_cleanup(self):
        raw = ("第一章 渡口\r\n\r\n一艘  小船\r\n停在岸边。\r\n\r\n\r\n更多精彩 http://ads.example.org"
               "\r\n\r\n引文：甲  乙\n下一句没有标点\n再接一句。\n\n")
        result = prepare(raw)
        self.assertEqual(result.text, "第一章 渡口\n\n　　一艘 小船停在岸边。\n\n　　引文：甲 乙\n　　下一句没有标点再接一句。")
        self.assertEqual(result.heading_lines, [0])
        self.assertEqual(result.stats.as_dict(), {
            "lines_in": 13, "lines_out": 4, "ads_removed": 1, "llm_ads_removed": 0,
            "inline_ads_stripped": 0, "meta_removed": 0, "headings_protected": 1,
            "blanks_collapsed": 3, "lines_merged": 2, "spaces_normalized": 2,
        })

    def test_no_leading_or_trailing_blank_and_no_artificial_line_count(self):
        for raw, expected, count in [("", "", 0), ("\n\n\n", "", 0), ("\n\n一行\n\n", "一行", 1)]:
            with self.subTest(raw=raw):
                result = prepare(raw)
                self.assertEqual(result.text, expected)
                self.assertEqual(result.stats.lines_out, count)
