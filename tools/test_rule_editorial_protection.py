from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from autobookforge.core.cleaner import clean_text
from autobookforge.corrector.engine import CorrectionEngine
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class EditorialProtectionTests(unittest.TestCase):
    def test_exact_citations_and_attribution_but_not_adjacent_prose(self):
        source = "叙事做为说明。\r\n原文引录：“做为记号”。\r\n来源：做为档案 https://archive.example.org/\r\n旁白做为示例。"
        expected = source.replace("叙事做为", "叙事作为").replace("旁白做为", "旁白作为")
        starts = [source.index("做为"), source.rindex("做为")]
        for level in (1, 2):
            with self.subTest(level=level):
                result = CorrectionEngine(level=level).correct(source)
                self.assertEqual(result.text, expected)
                self.assertEqual([c.start for c in result.corrections], starts)
                self.assertTrue(all(source[c.start:c.end] == c.original for c in result.corrections))

    def test_real_default_corrected_epub_keeps_author_citation(self):
        with TemporaryDirectory() as temp:
            p = Path(temp)
            source = p / "book.txt"
            original = "第一章 海湾\n\n独立叙事做为说明。\n\n引文：“做为记号”。\n\n这是普通后文。" + "船停岸边。" * 70
            source.write_text(original, encoding="utf-8")
            pipeline = AutoBookPipeline(cache_dir=str(p / "cache"))
            result = pipeline.run(str(source), PipelineOptions(output_dir=str(p / "out"), title="Review Witness",
                                  cover=False, correct_level=2, font_embed="none", use_cache=False))
            self.assertTrue(result.success)
            with ZipFile(result.output_files["epub"]) as epub:
                body = "".join(epub.read(n).decode() for n in epub.namelist() if n.endswith(".xhtml"))
            self.assertIn("“做为记号”", body)
            self.assertIn("独立叙事作为说明", body)
            self.assertEqual(source.read_text(encoding="utf-8"), original)

    def test_smart_wrap_keeps_citation_boundary_and_cache_cannot_rewrite_it(self):
        original = "普通前句\n引文：做为旧写法\n普通后句做为示例。"
        prepared, _ = clean_text(original, paragraph_indent=False)
        self.assertEqual(prepared, original)

        class OldCache:
            def make_key(self, text, _level):
                if "引文：" in text:
                    raise AssertionError("protected context reached old whole-text cache")
                return text

            def get(self, _key):
                return None

            def set(self, _key, _value):
                pass

        result = CorrectionEngine(level=2, cache=OldCache()).correct(prepared)
        self.assertEqual(result.text, original.replace("普通后句做为", "普通后句作为"))
