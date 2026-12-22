"""Packaged coverage for horizontal openers and CSS-off baseline semantics."""
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.chapter_figure import InlineFigureCollection, InlineFigureSpec
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from make_chapter_texture import render_texture


class OpenerTypographyTest(unittest.TestCase):
    def test_only_horizontal_chapter_opener_has_composition_class(self):
        first = render_texture("moon-gate")
        second = render_texture("field-specimen")
        opener = InlineFigureSpec(0, None, first, sha256(first).hexdigest(), "First alt", "First caption", "First")
        inline = InlineFigureSpec(1, "Second body.", second, sha256(second).hexdigest(), "Second alt", "Second caption")
        book = BookSplit("Proof", [Chapter(0, "First", "First body."), Chapter(1, "Second", "Second body.")])
        with TemporaryDirectory() as temp:
            root = Path(temp)
            horizontal = root / "horizontal.epub"
            vertical = root / "vertical.epub"
            build_epub(book, str(horizontal), inline_figure=InlineFigureCollection((opener, inline)))
            build_epub(book, str(vertical), inline_figure=opener, vertical=True)

            def inspect(archive, expected_images, chapter_has_class):
                with ZipFile(archive) as zipped:
                    self.assertEqual(zipped.read("EPUB/images/figure-001.png"), expected_images[0])
                    css = zipped.read("EPUB/style/main.css").decode()
                    self.assertIn(".abf-chapter-opener {", css)
                    self.assertIn("padding-left: 28px;", css)
                    self.assertIn(".abf-chapter-opener > .chapter-body", css)
                    for i, should_have in enumerate(chapter_has_class):
                        chapter = ET.fromstring(zipped.read(f"EPUB/chap_{i:04d}.xhtml"))
                        wrapper = chapter.find(".//{*}body/{*}div")
                        self.assertEqual("abf-chapter-opener" in wrapper.get("class", "").split(), should_have)
                        if i == 0:
                            self.assertEqual([el.tag.rsplit("}", 1)[-1] for el in wrapper], ["h1", "figure", "div"])
                            self.assertEqual(wrapper[0].text, "First")
                            self.assertEqual(wrapper[1].find("{*}img").get("width"), "216")
                            self.assertEqual(wrapper[1].find("{*}img").get("alt"), "First alt")
                            self.assertEqual(wrapper[1].find("{*}figcaption").text, "First caption")
                            self.assertEqual(wrapper[2].find("{*}p").text, "First body.")
            inspect(horizontal, (first, second), (True, False))
            inspect(vertical, (first,), (False, False))
