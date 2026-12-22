from pathlib import Path
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET
from zipfile import ZipFile
import unittest

from autobookforge.core.authored_chapter_scope import validate_explicit_chapter_numbering
from autobookforge.core.splitter import infer_title, split_chapters
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


def manuscript(titles):
    return "\n\n".join(part for title in titles for part in (title, "正文原样保留。" * 35))


class ExplicitFullwidthChapterTests(unittest.TestCase):
    def test_real_epub_navigation_and_chapter_heading_glyphs(self):
        examples = [
            ("第１章 渡口", "第２回 渔灯"),
            ("Chapter １．Morning", "Chapter ２: Evening"),
        ]
        with TemporaryDirectory() as temp:
            p = Path(temp)
            pipeline = AutoBookPipeline(cache_dir=str(p / "cache"))
            for i, titles in enumerate(examples):
                with self.subTest(titles=titles):
                    source = p / f"book-{i}.txt"
                    raw = manuscript(titles)
                    source.write_text(raw, encoding="utf-8")
                    result = pipeline.run(str(source), PipelineOptions(
                        output_dir=str(p / f"out-{i}"), title="Fullwidth Witness", cover=False,
                        font_embed="none", use_cache=False, llm=False, correct_level=0,
                    ))
                    self.assertTrue(result.success, result.message)
                    self.assertEqual(result.chapter_count, len(titles))
                    with ZipFile(result.output_files["epub"]) as epub:
                        nav = ET.fromstring(epub.read("EPUB/nav.xhtml"))
                        self.assertEqual([a.text for a in nav.findall(".//{*}a")], list(titles))
                        for j, title in enumerate(titles):
                            chapter = ET.fromstring(epub.read(f"EPUB/chap_{j:04d}.xhtml"))
                            self.assertEqual(chapter.find(".//{*}h1").text, title)
                    self.assertEqual(source.read_text(encoding="utf-8"), raw)

    def test_duplicate_mixed_width_and_title_inference_use_strong_family(self):
        with self.assertRaisesRegex(ValueError, "Ambiguous explicit"):
            validate_explicit_chapter_numbering(manuscript(("第1章 渡口", "第１章 误印", "第２章 渔灯")))
        book = split_chapters(manuscript(("第１卷 河西", "第１章 渡口", "第２章 渔灯")))
        self.assertEqual([c.number for c in book.chapters if c.level == 2], [1, 2])
        self.assertIn("第１卷 河西", book.volume_titles)
        self.assertEqual(infer_title("第１章 渡口\n可靠书名"), "可靠书名")
        raw = manuscript(("１", "２"))
        weak = split_chapters(raw)
        self.assertEqual(len(weak.chapters), 1)
        self.assertIn("１", weak.chapters[0].content)
