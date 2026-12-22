from hashlib import sha256
from io import BytesIO
from pathlib import Path
import tempfile
import unittest
from zipfile import ZipFile

from PIL import Image

from autobookforge.core.chapter_figure import InlineFigureSpec
from autobookforge.core.epub_builder import build_epub, normalize_style, style_choices
from autobookforge.core.epub_baseline import compare
from autobookforge.core.splitter import BookSplit, Chapter


class OpenfolioLayoutCandidateTest(unittest.TestCase):
    def test_real_split_opening_stylesheet_preserves_order_and_art(self):
        self.assertEqual(normalize_style("开卷"),"openfolio")
        self.assertEqual([p["id"] for p in style_choices()].count("openfolio"),1)
        buf=BytesIO()
        Image.new("RGB",(320,160),"#d9e0d8").save(buf,"PNG")
        raw=buf.getvalue()
        book=BookSplit("山河手记",[Chapter(0,"第一章 青山长河","此处保留原稿阅读顺序。\n第二段依旧准确。"),
                                Chapter(1,"第二章 后记","纯文本章节不新增图。")])
        figure=InlineFigureSpec(0,None,raw,sha256(raw).hexdigest(),"原创图示","合成图示",chapter_title=book.chapters[0].title)
        with tempfile.TemporaryDirectory() as tmp:
            d=Path(tmp)
            for style in ("literary","marginal","openfolio"):
                build_epub(book,str(d/f"{style}.epub"),style=style,author="示例作者",title_page=False,inline_figure=figure)
            with ZipFile(d/"openfolio.epub") as z:
                css=z.read("EPUB/style/main.css").decode("utf8")
                self.assertIn("grid-template-columns: minmax(0, 2fr) minmax(0, 3fr)",css)
                self.assertIn("grid-column: 1 / -1;",css)
                self.assertIn("max-width: 32em",css)
                self.assertEqual(z.read("EPUB/images/figure-001.png"),raw)
            for style in ("literary","marginal"):
                report=compare((d/f"{style}.epub").read_bytes(),(d/"openfolio.epub").read_bytes())
                self.assertEqual(report["state"],"matched_scope",report)