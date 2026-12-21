from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.dramatic_script import DramaticScript, ScriptDirection, ScriptSpeech
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class DramaticScriptTest(unittest.TestCase):
    def test_typed_roles_and_ordinary_dialogue_in_real_archive(self):
        rows = (ScriptSpeech("简青：", "窗下的蓝灯亮了。"), ScriptDirection("（钟响，停顿。）"),
                ScriptSpeech("店员：", "纸风车留在窗边。"))
        prose = "“找票吗？”简青隔着窗问。"
        body = "\n".join((prose, rows[0].cue, rows[0].speech, rows[1].text, rows[2].cue, rows[2].speech, "卷后说明。"))
        book = BookSplit("关站以前", [Chapter(0, "灯影两边", body)])
        with TemporaryDirectory() as tmp:
            out = Path(tmp) / "script.epub"
            build_epub(book, str(out), dramatic_script=DramaticScript(0, rows), title_page=False)
            with ZipFile(out) as archive:
                root = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                css = archive.read("EPUB/style/main.css").decode()
        body = list(root.find(".//{*}div[@class='chapter-body']"))
        self.assertEqual(body[0].text, prose)
        self.assertEqual(body[2].text, "卷后说明。")
        self.assertEqual([el.get("class") for el in body[1]], ["script-turn", "script-stage", "script-turn"])
        self.assertEqual([c.text for c in body[1].iter("{http://www.w3.org/1999/xhtml}strong")], ["简青：", "店员："])
        self.assertEqual(body[1][1].text, rows[1].text)
        self.assertEqual([elem.text for elem in body[1].findall("{*}div/{*}p[@class='script-speech']")],
                         [rows[0].speech, rows[2].speech])
        self.assertIn("@media (min-width: 40em)", css)

    def test_stale_or_ambiguous_sequence_never_writes(self):
        script = DramaticScript(0, (ScriptSpeech("甲：", "甲的正文。"), ScriptDirection("停顿。")))
        raw = "甲：\n甲的正文。\n停顿。"
        with TemporaryDirectory() as tmp:
            out = Path(tmp) / "not-created" / "script.epub"
            for body in (raw + "\n" + raw, raw.replace("停顿。", "退场。")):
                with self.assertRaises(ValueError):
                    build_epub(BookSplit("标题", [Chapter(0, "第一场", body)]), str(out), dramatic_script=script)
                self.assertFalse(out.parent.exists())
