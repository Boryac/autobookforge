import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from autobookforge.corrector.engine import CorrectionEngine
from autobookforge.corrector.report import build_report, build_segments, to_markdown
from autobookforge.pipeline.cache import CorrectionCache
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class CorrectionOffsetTests(unittest.TestCase):
    def engine(self, directory, replacement, cache=None):
        p = Path(directory)
        (p/"rules.json").write_text(json.dumps({"literal": [{"wrong": "旧", "right": replacement}]}), encoding="utf-8")
        (p/"confusion.json").write_text(json.dumps({"groups": ["明名"]}), encoding="utf-8")
        (p/"lexicon.txt").write_text("名城\n", encoding="utf-8")
        return CorrectionEngine(level=2, rules_path=str(p/"rules.json"), confusion_path=str(p/"confusion.json"),
                                lexicon_path=str(p/"lexicon.txt"), cache=cache)

    def test_expand_contract_and_delete_boundary_rebase_unchanged_ngram(self):
        with TemporaryDirectory() as temp:
            for raw, replacement, expected, offset in [
                ("旧明城", "旧新", "旧新名城", 1),
                ("前旧明城", "", "前名城", 2),
                ("旧明城\n引文：旧明城\n旧明城", "旧新", "旧新名城\n引文：旧明城\n旧新名城", 1),
            ]:
                with self.subTest(raw=raw):
                    result = self.engine(temp, replacement).correct(raw)
                    self.assertEqual(result.text, expected)
                    matches = [c for c in result.corrections if c.source == "ngram"]
                    self.assertEqual(matches[0].start, offset)
                    self.assertTrue(all(raw[c.start:c.end] == c.original for c in result.corrections))
                    self.assertEqual(result.withheld_corrections, 0)
                    self.assertTrue(build_report(raw, result.text, result.corrections)["summary"]["diff_complete"])
                    segments = build_segments(raw, result.corrections)
                    self.assertEqual("".join(c.get("replacement", c["text"]) for c in segments), expected)

    def test_overlap_preserves_actual_text_and_withholds_both_unfaithful_rows(self):
        with TemporaryDirectory() as temp:
            cache = CorrectionCache(str(Path(temp)/"cache"))
            for used in (cache, CorrectionCache(str(Path(temp)/"cache"))):
                result = self.engine(temp, "旧明", used).correct("旧城")
                self.assertEqual(result.text, "旧名城")
                self.assertEqual(result.corrections, [])
                self.assertEqual(result.withheld_corrections, 2)
                self.assertEqual(result.stats()["withheld_corrections"], 2)

    def test_real_epub_report_surfaces_omissions_without_changing_output(self):
        with TemporaryDirectory() as temp:
            p = Path(temp)
            source = p / "book.txt"
            original = "第一章 海湾\n\n旧城东岸。\n\n引文：旧城原貌。\n"
            source.write_text(original, encoding="utf-8")
            pipe = AutoBookPipeline(cache_dir=str(p / "cache"))
            engine = self.engine(temp, "旧明")
            with patch("autobookforge.pipeline.orchestrator.create_engine_from_config", return_value=engine):
                result = pipe.run(str(source), PipelineOptions(
                    output_dir=str(p/"out"), title="Review Witness", cover=False, font_embed="none",
                    correct_level=2, use_cache=False,
                ))
            self.assertTrue(result.success)
            self.assertEqual(result.correct_stats["withheld_corrections"], 2)
            self.assertFalse(result.correct_stats["diff_complete"])
            self.assertEqual(result.report["summary"]["withheld_corrections"], 2)
            self.assertFalse(result.report["summary"]["diff_complete"])
            self.assertEqual(result.report["corrections"], [])
            self.assertEqual(result.report["chapters"][0]["withheld_corrections"], 2)
            self.assertIn("未列出 2 条", to_markdown(result.report))
            with ZipFile(result.output_files["epub"]) as epub:
                body = "".join(epub.read(n).decode() for n in epub.namelist() if n.endswith(".xhtml"))
            self.assertIn("旧名城东岸", body)
            self.assertIn("引文：旧城原貌", body)
            self.assertEqual(source.read_text(encoding="utf-8"), original)
            preview = build_report("旧城东岸。", "旧名城东岸。", [])
            self.assertFalse(preview["summary"]["diff_complete"])
            self.assertEqual(preview["corrections"], [])
            self.assertIn("明细不完整", to_markdown(preview))
