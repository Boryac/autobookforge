import tempfile
from hashlib import sha256
from io import BytesIO
from pathlib import Path
from xml.etree import ElementTree as ET
from zipfile import ZipFile
import unittest
from PIL import Image

from autobookforge.core.authored_chat import AuthoredChat, ChatTurn
from autobookforge.core.chapter_figure import InlineFigureSpec
from autobookforge.core.epub_builder import build_epub,normalize_style,style_choices
from autobookforge.core.epub_baseline import compare
from autobookforge.core.splitter import BookSplit,Chapter


class TaleschatLayoutTest(unittest.TestCase):
    def test_exact_native_speaker_message_sequence_and_opening_art(self):
        self.assertEqual(normalize_style("叙语"),"taleschat")
        self.assertEqual([p["id"] for p in style_choices()].count("taleschat"),1)
        turns=(ChatTurn("阿芦","河面的雾逐渐散开，旧渡口的石阶也慢慢显露在远处。","left"),
               ChatTurn("林青","我们沿旧路线返回。","right"))
        ch=Chapter(0,"第一章 晚渡","前记保留。\n"+"\n".join(x for t in turns for x in (t.speaker,t.message))+"\n尾记保留。")
        book=BookSplit("渡口",[ch])
        pic=BytesIO(); Image.new("RGB",(220,110),"#d0d9c9").save(pic,"PNG")
        blob=pic.getvalue()
        figure=InlineFigureSpec(0,None,blob,sha256(blob).hexdigest(),"合成原图","原创合成图示",chapter_title=ch.title)
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            for style in ("literary","taleschat"):
                build_epub(book,str(root/f"{style}.epub"),style=style,title_page=False,page_ornament="none",
                           authored_chat=AuthoredChat(0,turns),inline_figure=figure)
            with ZipFile(root/"taleschat.epub") as z:
                css=z.read("EPUB/style/main.css").decode("utf8")
                self.assertIn("max-width:76%",css)
                self.assertIn("max-width:92%",css)
                doc=ET.fromstring(z.read("EPUB/chap_0000.xhtml"))
                nodes=doc.findall(".//{*}ol[@class='abf-chat']/{*}li")
                self.assertEqual([node.get("class") for node in nodes],["abf-chat-left","abf-chat-right"])
                for i,node in enumerate(nodes):
                    self.assertEqual(node.findtext(".//{*}p[@class='abf-chat-sender']/{*}strong"),turns[i].speaker)
                    self.assertEqual(node.findtext(".//{*}p[@class='abf-chat-message']"),turns[i].message)
                self.assertEqual(z.read("EPUB/images/figure-001.png"),blob)
            self.assertEqual(compare((root/"literary.epub").read_bytes(),(root/"taleschat.epub").read_bytes())["state"],"matched_scope")