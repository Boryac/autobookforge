"""Check chapter ornament selection in exported Python EPUBs."""

import re
import unittest
import zipfile
from pathlib import Path
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET

from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class ChapterOrnamentArchiveTest(unittest.TestCase):
    def test_chapter_opener_obeys_selected_mode_across_styles(self):
        ns = {"x": "http://www.w3.org/1999/xhtml"}
        text = ["First paragraph. " * 40, "Second paragraph."]
        book = BookSplit("Example Book", [Chapter(0, "Chapter One", "\n".join(text), 2, None, None)])

        with TemporaryDirectory() as tmp:
            for style in ("minimal", "literary", "classic", "business", "guoxue"):
                for mode in ("chapter", "none", "segment"):
                    with self.subTest(style=style, mode=mode):
                        out = Path(tmp) / f"{style}-{mode}.epub"
                        build_epub(book, str(out), style=style, title_page=False, page_ornament=mode)
                        with zipfile.ZipFile(out) as archive:
                            chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                            css = archive.read("EPUB/style/main.css").decode("utf-8")
                        heading = chapter.find(".//x:h1", ns)
                        self.assertEqual(heading.text, "Chapter One")
                        classes = heading.attrib["class"].split()
                        self.assertIn("chapter-title", classes)
                        self.assertEqual("no-opening-ornament" in classes, mode != "chapter")
                        paragraphs = chapter.findall('.//x:div[@class="chapter-body"]/x:p', ns)
                        self.assertEqual(sum(p.get("class") == "page-rule" for p in paragraphs), mode == "segment")
                        self.assertEqual(
                            [p.text for p in paragraphs if p.get("class") != "page-rule"],
                            [line.strip() for line in text],
                        )
                        self.assertRegex(
                            css,
                            re.compile(
                                r"\.chapter-title\.no-opening-ornament::before,\s*"
                                r"\.chapter-title\.no-opening-ornament::after\s*"
                                r"\{[^}]*content:\s*none\s*;"
                            ),
                        )
