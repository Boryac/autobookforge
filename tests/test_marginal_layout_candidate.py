from hashlib import sha256
from io import BytesIO
from pathlib import Path
import tempfile
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from PIL import Image

from autobookforge.core.chapter_figure import InlineFigureSpec
from autobookforge.core.epub_builder import build_epub, normalize_style, style_choices, resolve_style_css
from autobookforge.core.epub_baseline import compare
from autobookforge.core.splitter import BookSplit, Chapter


class MarginalLayoutCandidateTest(unittest.TestCase):
    def test_actual_epub_uses_same_semantic_content_with_distinct_rail_css(self):
        self.assertEqual(normalize_style("侧题"), "marginal")
        self.assertEqual([p["id"] for p in style_choices()].count("marginal"), 1)
        self.assertEqual(normalize_style("unknown-style"), "literary")
        art = BytesIO()
        Image.new("RGB",(220,100),"#e5dfd1").save(art,"PNG")
        png=art.getvalue()
        book=BookSplit("纸页",[Chapter(0,"第一章 古渡口与山石之间的长标题","桥头有一片落叶。\n我们循小路而行。"),
                              Chapter(1,"第二章 后记","最后的旅记依旧清晰。")])
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            figure=InlineFigureSpec(0,None,png,sha256(png).hexdigest(),"示例原图","原始本地示例",
                                    chapter_title=book.chapters[0].title)
            for style in ("literary","marginal"):
                path=root/f"{style}.epub"
                build_epub(book,str(path),style=style,author="作者",title_page=False,page_ornament="none",
                           inline_figure=figure)
                with ZipFile(path) as z:
                    css=z.read("EPUB/style/main.css").decode("utf8")
                    self.assertIn("grid-template-columns: minmax(8rem, 1fr) minmax(0, 3fr)" if style=="marginal" else
                                  resolve_style_css("literary"),css)
                    if style=="marginal": self.assertIn("text-wrap: balance", css)
                    doc=ET.fromstring(z.read("EPUB/chap_0000.xhtml"))
                    wrapper=doc.find(".//{*}div[@class='abf-indent-space abf-chapter-opener']")
                    self.assertIsNotNone(wrapper)
                    self.assertEqual([el.tag.split("}")[-1] for el in wrapper],["h1","figure","div"])
                    self.assertEqual(wrapper[0].text,book.chapters[0].title)
                    self.assertEqual(wrapper[1].find("{*}figcaption").text,"原始本地示例")
                    self.assertEqual([x.text for x in wrapper[2].findall("{*}p")],book.chapters[0].content.splitlines())
                    self.assertEqual(z.read("EPUB/images/figure-001.png"),png)
            result=compare((root/"literary.epub").read_bytes(),(root/"marginal.epub").read_bytes())
            self.assertEqual(result["state"],"matched_scope",result)