from pathlib import Path
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET
from zipfile import ZipFile
import unittest

from autobookforge.core.authored_verse import AuthoredVerse
from autobookforge.core.cleaner import clean_text
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


ROWS = (
    "نمی\u200cروم 册页 👩\u200d💻",
    "dis\u00adcretion 甲\u2060乙 丙\u200b丁",
)


class AuthoredUnicodeTests(unittest.TestCase):
    def test_default_clean_preserves_semantic_joiners_and_breaks(self):
        source = "\ufeff" + "\n\n".join(row + "。" for row in ROWS)
        cleaned, _ = clean_text(source, paragraph_indent=False)
        self.assertEqual(cleaned, source.removeprefix("\ufeff"))

    def test_pipeline_preserves_exact_body_and_selected_hard_verse(self):
        with TemporaryDirectory() as temp:
            p = Path(temp)
            book = p / "book.txt"
            stanza = tuple(row + "。" for row in ROWS)
            book.write_text("\n\n".join((*stanza, "另有说明，不属于诗节。")), encoding="utf-8")
            pipeline = AutoBookPipeline(cache_dir=str(p / "cache"))
            cfg = dict(title="Unicode Witness", cover=False, language="zh-Hans",
                       font_embed="none", use_cache=False, llm=False, correct_level=2)
            normal = pipeline.run(str(book), PipelineOptions(output_dir=str(p / "normal"), **cfg))
            self.assertTrue(normal.success, normal.message)
            with ZipFile(normal.output_files["epub"]) as epub:
                xml = ET.fromstring(epub.read("EPUB/chap_0000.xhtml"))
                prose = "\n".join(xml.itertext())
                for row in stanza:
                    self.assertIn(row, prose)

            verse = pipeline.run(str(book), PipelineOptions(
                output_dir=str(p / "verse"), authored_verse=AuthoredVerse(0, (stanza,)), **cfg))
            self.assertTrue(verse.success, verse.message)
            with ZipFile(verse.output_files["epub"]) as epub:
                chapter = ET.fromstring(epub.read("EPUB/chap_0000.xhtml"))
                group = chapter.find(".//{*}div[@class='authored-verse']")
                self.assertIsNotNone(group)
                self.assertEqual([node.text for node in group.findall(".//{*}span")], list(stanza))
                self.assertIsNotNone(group.find(".//{*}br"))
