"""Archive-level checks for the explicit chapter artwork route."""

import hashlib
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
import zipfile

from PIL import Image

from autobookforge.core.epub_builder import build_epub
from autobookforge.core.chapter_figure import InlineFigureSpec
from autobookforge.core.splitter import BookSplit, Chapter


def png(size=(8, 4), *, animated=False):
    data = BytesIO()
    image = Image.new("RGB", size, (20, 80, 120))
    if animated:
        image.save(data, format="PNG", save_all=True,
                   append_images=[Image.new("RGB", size, (120, 80, 20))])
    else:
        image.save(data, format="PNG")
    return data.getvalue()


def spec(data, *, digest=None, chapter=0, alt="潮尺 & 台阶", caption="图一　台阶与潮尺"):
    return InlineFigureSpec(
        chapter_index=chapter, after_paragraph="交接完成。", png=data,
        sha256=digest or hashlib.sha256(data).hexdigest(), alt=alt, caption=caption,
    )


def book(*lines):
    return BookSplit("潮线之前", [Chapter(0, "渡口", "\n".join(lines), 2, None, None)])


class InlineFigureArchiveTest(unittest.TestCase):
    def test_archive_contains_exact_figure_after_authored_paragraph(self):
        source = png()
        with TemporaryDirectory() as tmp:
            out = Path(tmp) / "figure.epub"
            build_epub(book("查潮尺。", "交接完成。", "夜间只记录。"), str(out),
                       style="guoxue", title_page=False, page_ornament="none",
                       inline_figure=spec(source))
            with zipfile.ZipFile(out) as archive:
                self.assertEqual(archive.read("EPUB/images/figure-001.png"), source)
                package = ET.fromstring(archive.read("EPUB/content.opf"))
                figure_items = package.findall(
                    ".//{*}item[@href='images/figure-001.png'][@media-type='image/png']"
                )
                self.assertEqual(len(figure_items), 1)
                self.assertIsNone(package.find(".//{*}itemref[@idref='chapter_figure']"))
                xhtml = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
        children = list(xhtml.find(".//{*}div[@class='chapter-body']"))
        self.assertEqual([node.tag.rsplit("}", 1)[-1] for node in children], ["p", "p", "figure", "p"])
        self.assertEqual([children[i].text for i in (0, 1, 3)], ["查潮尺。", "交接完成。", "夜间只记录。"])
        img = children[2].find("{*}img")
        self.assertEqual(img.attrib, {"src": "images/figure-001.png", "alt": "潮尺 & 台阶", "width": "8"})
        self.assertEqual([c.text for c in children[2].findall("{*}figcaption")], ["图一　台阶与潮尺"])

    def test_wide_archive_figure_keeps_bytes_and_caps_css_off_fallback(self):
        source = png((1024, 512))
        with TemporaryDirectory() as tmp:
            out = Path(tmp) / "wide.epub"
            build_epub(book("\u4ea4\u63a5\u5b8c\u6210\u3002"), str(out),
                       style="guoxue", vertical=True, title_page=False,
                       inline_figure=spec(source))
            with zipfile.ZipFile(out) as archive:
                self.assertEqual(archive.read("EPUB/images/figure-001.png"), source)
                chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                css_members = [name for name in archive.namelist() if name.endswith(".css")]
                main_css = archive.read("EPUB/style/main.css")
                self.assertRegex(main_css, rb"\.abf-chapter-figure > figcaption \{[^}]*color-scheme: light dark;[^}]*color: CanvasText;[^}]*background-color: Canvas;")
                self.assertTrue(any(b".abf-vertical .abf-chapter-figure > img {\n  max-width: 90vw;\n}" in archive.read(name).replace(b"\r\n", b"\n")
                                    for name in css_members))
        fixture = chapter.find(".//{*}figure[@class='abf-chapter-figure']")
        self.assertIsNotNone(fixture)
        image = fixture.find("{*}img")
        self.assertEqual(image.attrib["width"], "216")
        self.assertNotIn("height", image.attrib)
        self.assertIsNotNone(fixture.find("{*}figcaption"))

    def test_invalid_selection_or_png_is_rejected_before_any_write(self):
        source = png()
        cases = [
            ("duplicate anchor", book("交接完成。", "交接完成。"), spec(source)),
            ("missing anchor", book("夜间只记录。"), spec(source)),
            ("missing chapter", book("交接完成。"), spec(source, chapter=1)),
            ("digest mismatch", book("交接完成。"), spec(source, digest="0" * 64)),
            ("PNG signature only", book("交接完成。"), spec(source[:8])),
            ("oversize dimension", book("交接完成。"), spec(png((8193, 1)))),
            ("animated PNG", book("交接完成。"), spec(png(animated=True))),
            ("oversize bytes", book("交接完成。"), spec(b"x" * (8 * 1024 * 1024 + 1))),
            ("blank alt", book("交接完成。"), spec(source, alt=" ")),
            ("blank caption", book("交接完成。"), spec(source, caption="")),
        ]
        with TemporaryDirectory() as tmp:
            out = Path(tmp) / "not-created" / "figure.epub"
            for label, manuscript, figure in cases:
                with self.subTest(label=label):
                    with self.assertRaises(ValueError):
                        build_epub(manuscript, str(out), inline_figure=figure)
                    self.assertFalse(out.parent.exists())

    def test_legacy_chapter_still_escapes_literal_markup(self):
        with TemporaryDirectory() as tmp:
            out = Path(tmp) / "plain.epub"
            build_epub(book("交接完成。", "<figure>literal</figure>"), str(out), title_page=False)
            with zipfile.ZipFile(out) as archive:
                chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                self.assertNotIn("EPUB/images/figure-001.png", archive.namelist())
        self.assertIsNone(chapter.find(".//{*}figure"))
        self.assertEqual(chapter.findall(".//{*}div[@class='chapter-body']/{*}p")[-1].text,
                         "<figure>literal</figure>")
