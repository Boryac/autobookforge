from pathlib import Path
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET
from zipfile import ZipFile
import unittest

from autobookforge.core.epub_builder import build_epub
from autobookforge.core.ornaments import title_page_xhtml
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class ExplicitPublicationCreditsTests(unittest.TestCase):
    def test_pipeline_missing_credits_are_not_claimed_and_source_notice_survives(self):
        with TemporaryDirectory() as temp:
            p = Path(temp)
            source = p / "credits.txt"
            text = "版权声明：原稿版权由作者保留。\n\n这里是另一个明确由作者写下的正文段落。"
            source.write_text(text, encoding="utf-8")
            result = AutoBookPipeline(cache_dir=str(p / "cache")).run(str(source), PipelineOptions(
                output_dir=str(p / "out"), title="Credits Witness", cover=False, llm=False,
                font_embed="none", use_cache=False, correct_level=0,
            ))
            self.assertTrue(result.success, result.message)
            with ZipFile(result.output_files["epub"]) as book:
                root = ET.fromstring(book.read("EPUB/content.opf"))
                self.assertIsNone(root.find(".//{*}publisher"))
                self.assertIsNone(root.find(".//{*}rights"))
                front = ET.fromstring(book.read("EPUB/titlepage.xhtml"))
                self.assertIsNone(front.find(".//{*}p[@class='tp-imprint']"))
                body = ET.fromstring(book.read("EPUB/chap_0000.xhtml"))
                self.assertIn("版权声明：原稿版权由作者保留。", "".join(body.itertext()))
            self.assertEqual(source.read_text(encoding="utf-8"), text)

    def test_intentional_real_labels_and_unknown_blank_are_distinct(self):
        fixture = BookSplit("Credits witness", [Chapter(0, "Opening", "From the manuscript.")])
        with TemporaryDirectory() as temp:
            p = Path(temp)
            for index, (publisher, imprint) in enumerate([
                ("North & Bridge Press", "Cloud <River> Editions"),
                ("AutoBookForge", "AutoBookForge 精排"),
                ("  ", "　 "),
            ]):
                with self.subTest(publisher=publisher, imprint=imprint):
                    epub = p / f"fixture-{index}.epub"
                    build_epub(fixture, str(epub), author="Actual Author", publisher=publisher, imprint=imprint)
                    with ZipFile(epub) as book:
                        root = ET.fromstring(book.read("EPUB/content.opf"))
                        front = ET.fromstring(book.read("EPUB/titlepage.xhtml"))
                        dc = root.find(".//{*}publisher")
                        label = front.find(".//{*}p[@class='tp-imprint']")
                        self.assertEqual(dc.text if dc is not None else None, publisher.strip() or None)
                        self.assertEqual(label.text if label is not None else None, imprint.strip() or None)
                        self.assertEqual(root.find(".//{*}creator").text, "Actual Author")
        self.assertNotIn("tp-imprint", title_page_xhtml("Unspecified imprint"))
