from pathlib import Path
import tempfile
import unittest
from zipfile import ZipFile

from autobookforge.core.epub_builder import build_epub, normalize_style, style_choices
from autobookforge.core.epub_baseline import compare
from autobookforge.core.splitter import BookSplit, Chapter


class DoubleColumnLayoutCandidateTest(unittest.TestCase):
    def test_actual_epub_uses_responsive_columns_without_reordering(self):
        self.assertEqual(normalize_style("双栏"),"doublecolumn")
        self.assertEqual([p["id"] for p in style_choices()].count("doublecolumn"),1)
        prose="第一段保留明确阅读顺序。\n第二段提供单独的编辑内容。\n后记依旧是原文。"
        book=BookSplit("阅读札记",[Chapter(0,"第一章 阅读札记",prose)])
        with tempfile.TemporaryDirectory() as tmp:
            path=Path(tmp)
            for style in ("literary","doublecolumn"):
                build_epub(book,str(path/f"{style}.epub"),style=style,title_page=False,page_ornament="none")
            with ZipFile(path/"doublecolumn.epub") as archive:
                css=archive.read("EPUB/style/main.css").decode("utf8")
                self.assertIn("column-width: 18em;",css)
                self.assertIn("column-count: 2;",css)
                self.assertIn("@media screen and (min-width: 44em)",css)
                chapter=archive.read("EPUB/chap_0000.xhtml")
                with ZipFile(path/"literary.epub") as baseline:
                    self.assertEqual(chapter,baseline.read("EPUB/chap_0000.xhtml"))
            report=compare((path/"literary.epub").read_bytes(),(path/"doublecolumn.epub").read_bytes())
            self.assertEqual(report["state"],"matched_scope",report)