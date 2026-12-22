from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from autobookforge.core.encoding import detect_and_convert
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from autobookforge.corrector.report import build_report, to_json, to_markdown
from autobookforge.corrector.typography_advice import MAX_FINDINGS, MAX_NESTING, MAX_CHARS, paired_punctuation_advice


class PunctuationAdviceTest(unittest.TestCase):
    def test_cross_paragraph_pairs_and_ordinary_quotes_are_not_flagged(self):
        text = "读《甲〈内〉\n\n后记》。【标签】。\n“不同段落里的引号\ndon't touch"
        self.assertEqual(paired_punctuation_advice(text)["findings"], [])

    def test_real_report_preserves_edit_summary_and_exact_original_offsets(self):
        original = "📚读《甲\r\n\r\n【乙〕】末"
        report = build_report(original, "separate corrected view", [], title="synthetic")
        advice = report["paired_punctuation_advice"]
        self.assertEqual(advice["offset_unit"], "unicode_code_point")
        self.assertEqual(advice["source_basis"], "preview_request_text")
        self.assertEqual(report["summary"]["total_corrections"], 0)
        self.assertEqual(report["corrections"], [])
        self.assertEqual(report["segments"][0]["text"], original)
        self.assertEqual([(x["code"], x["token"], x["expected"]) for x in advice["findings"]],
                         [("unclosed_open", "《", "》"), ("unexpected_close", "〕", "】")])
        for issue in advice["findings"]:
            self.assertEqual(original[issue["start"]:issue["end"]], issue["token"])
        self.assertEqual(advice["findings"][0]["start"], 2)
        self.assertIn("paired_punctuation_advice", to_json(report))
        self.assertIn("配对标点复核", to_markdown(report))

    def test_limits_are_explicit_and_no_partial_claim_on_deep_input(self):
        many = paired_punctuation_advice("》" * (MAX_FINDINGS + 1))
        self.assertEqual(len(many["findings"]), MAX_FINDINGS)
        self.assertTrue(many["truncated"])
        self.assertEqual(paired_punctuation_advice("《" * (MAX_NESTING + 1))["reason"], "nesting_limit")
        self.assertEqual(paired_punctuation_advice("a" * (MAX_CHARS + 1))["reason"], "source_limit")

    def test_full_epub_export_reports_decoded_precleaning_offsets(self):
        manuscript = (
            "\ufeff书名：河桥手记\r\n作者：合成作者\r\n\r\n第一章 雨后\r\n\r\n"
            "📚我走过桥，，然后读《旧标题。\r\n一路的灯都亮了。\r\n"
        )
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "fixture.txt"
            source.write_bytes(manuscript.encode("utf-8"))
            decoded = detect_and_convert(str(source))
            self.assertNotIn("\ufeff", decoded.text)
            self.assertIn("\r\n", decoded.text)
            pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))
            with patch("autobookforge.pipeline.orchestrator.default_config_path", return_value=None):
                result = pipeline.run(str(source), PipelineOptions(
                    output_dir=str(root / "out"), formats=["epub"], cover=False,
                    llm=False, correct_level=1, font_embed="none", use_cache=False,
                ))
            self.assertTrue(result.success, result.message)
            self.assertTrue(Path(result.output_files["epub"]).is_file())
            report = result.report
            self.assertGreater(report["clean_stats"]["meta_removed"], 0)
            self.assertLess(report["summary"]["original_chars"], len(decoded.text))
            self.assertEqual(report["summary"]["total_corrections"], 1)
            self.assertEqual(report["corrections"][0]["original"], "，，")
            advice = report["paired_punctuation_advice"]
            self.assertEqual(advice["source_basis"], "decoded_input_before_cleaning")
            self.assertEqual(len(advice["findings"]), 1)
            finding = advice["findings"][0]
            self.assertEqual(finding["start"], decoded.text.index("《"))
            self.assertEqual(decoded.text[finding["start"]:finding["end"]], "《")
            self.assertIn("解码后、清洗前的输入稿", to_markdown(report))
