from hashlib import sha256
from io import BytesIO
from pathlib import Path
import tempfile
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile
from PIL import Image

from autobookforge.core.chapter_figure import InlineFigureSpec
from autobookforge.core.epub_builder import build_epub, normalize_style, style_choices
from autobookforge.core.epub_baseline import compare
from autobookforge.core.splitter import BookSplit, Chapter


class AtlasFolioLayoutTest(unittest.TestCase):
    def test_native_caption_reading_order_unchanged(self):
        self.assertEqual(normalize_style("图鉴"),"atlasfolio")
        self.assertEqual([p["id"] for p in style_choices()].count("atlasfolio"),1)
        b=BytesIO()
        Image.new("RGB",(540,250),"#b4c3b3").save(b,"PNG")
        raw=b.getvalue()
        chapter=Chapter(0,"第一章 图版记录","原文位于图版和图注之后。\n图示不声称是真实历史作品。")
        book=BookSplit("图版札记",[chapter])
        art=InlineFigureSpec(0,None,raw,sha256(raw).hexdigest(),"合成图版",
            "这是作者明确提供的长图注与署名，图版保持原始比例。",chapter_title=chapter.title)
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            for style in ("literary","atlasfolio"):
                build_epub(book,str(root/f"{style}.epub"),style=style,inline_figure=art,author="示例作者",
                           title_page=False,page_ornament="none")
            with ZipFile(root/"atlasfolio.epub") as z:
                css=z.read("EPUB/style/main.css").decode("utf8")
                self.assertIn("grid-template-columns: minmax(0, 3fr) minmax(0, 1fr)",css)
                doc=ET.fromstring(z.read("EPUB/chap_0000.xhtml"))
                fig=doc.find(".//{*}figure[@class='abf-chapter-figure']")
                self.assertEqual([e.tag.split("}")[-1] for e in fig],["img","figcaption"])
                self.assertEqual(fig[1].text,art.caption)
                self.assertEqual(z.read("EPUB/images/figure-001.png"),raw)
            result=compare((root/"literary.epub").read_bytes(),(root/"atlasfolio.epub").read_bytes())
            self.assertEqual(result["state"],"matched_scope",result)