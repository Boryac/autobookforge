from pathlib import Path
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET
from zipfile import ZipFile
import unittest

from autobookforge.core.splitter import split_chapters
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


TITLES = ["前言", "第一章 渡口", "第二章 岸边", "后记：重印"]
SOURCE = "\n\n".join((TITLES[0], "敬呈", TITLES[1], "船停岸边。" * 35,
                         TITLES[2], "抵达河口。" * 35, TITLES[3], "完"))


class ExactFrontBackMatterTests(unittest.TestCase):
    def test_actual_epub_preserves_authored_short_preface_and_afterword(self):
        with TemporaryDirectory() as temp:
            p = Path(temp)
            src = p / "matter.txt"
            src.write_text(SOURCE, encoding="utf-8")
            result = AutoBookPipeline(cache_dir=str(p / "cache")).run(str(src), PipelineOptions(
                output_dir=str(p / "out"), title="Matter Witness", cover=False, llm=False,
                font_embed="none", use_cache=False, correct_level=0,
            ))
            self.assertTrue(result.success, result.message)
            with ZipFile(result.output_files["epub"]) as epub:
                nav = ET.fromstring(epub.read("EPUB/nav.xhtml"))
                self.assertEqual([node.text for node in nav.findall(".//{*}a")], TITLES)
                for leaf, text in [("0000", "敬呈"), ("0003", "完")]:
                    chap = ET.fromstring(epub.read(f"EPUB/chap_{leaf}.xhtml"))
                    self.assertEqual("".join(chap.find(".//{*}div[@class='chapter-body']").itertext()).strip(), text)
                prior = ET.fromstring(epub.read("EPUB/chap_0002.xhtml"))
                self.assertNotIn("完", "".join(prior.itertext()))
            self.assertEqual(src.read_text(encoding="utf-8"), SOURCE)

    def test_only_explicit_matter_is_added_and_empty_matter_still_dropped(self):
        with_empty = SOURCE + "\n\n跋\n\n致谢"
        book = split_chapters(with_empty)
        self.assertEqual([ch.title for ch in book.chapters], TITLES)
        self.assertEqual((book.chapters[0].content, book.chapters[-1].content), ("敬呈", "完"))
        loose = "前言不是这一段标题。\n\n第一章 渡口\n\n" + "船停。" * 60 + "\n\n第二章 岸边\n\n" + "抵达。" * 60
        incidental = split_chapters(loose)
        self.assertNotIn("前言不是这一段标题。", [ch.title for ch in incidental.chapters])
        self.assertIn("前言不是这一段标题。", "\n".join(ch.content for ch in incidental.chapters))

    def test_short_matter_does_not_merge_with_nearby_numbered_markers(self):
        short = "序言\n敬呈\n第一章 渡口\n舟过海口停在岸边。\n第二章 岸边\n潮声入耳直到天明。\n跋\n完"
        book = split_chapters(short)
        headings = [chapter.title for chapter in book.chapters]
        self.assertIn("序言", headings)
        self.assertIn("第一章 渡口", headings)
        self.assertIn("跋", headings)
        self.assertLess(headings.index("序言"), headings.index("第一章 渡口"))
        self.assertEqual(book.chapters[-1].content, "完")
