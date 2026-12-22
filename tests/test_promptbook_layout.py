from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.dramatic_script import DramaticScript, ScriptDirection, ScriptSpeech
from autobookforge.core.epub_builder import build_epub, normalize_style, style_choices
from autobookforge.core.splitter import BookSplit, Chapter


class PromptbookLayoutTest(unittest.TestCase):
    def test_promptbook_uses_wide_action_bands_and_top_label_dialogue_without_reordering(self):
        roles = (ScriptDirection("舞台右侧亮灯。"),
                 ScriptSpeech("值班员", "先别开门。"),
                 ScriptSpeech("来访者 & 同行人", "我们在这里等。"),
                 ScriptDirection("远处有人轻敲窗格。"),
                 ScriptDirection("左侧灯灭。"),
                 ScriptSpeech("值班员", "窗外有声音，先听完。"))
        lead, tail = "手稿夹页上保留第一幕。", "下一页为作者自记。"
        rows = [lead]
        for role in roles:
            rows.extend((role.cue, role.speech) if isinstance(role, ScriptSpeech) else (role.text,))
        rows.append(tail)
        book = BookSplit("夜窗", [Chapter(0, "第一幕", "\n".join(rows)),
                                 Chapter(1, "附记", "这是原稿附记。")])
        self.assertEqual(normalize_style("场记"), "promptbook")
        self.assertIn({"id": "promptbook", "label": "场记（候选）", "file": "promptbook.css"}, style_choices())
        with TemporaryDirectory() as scratch:
            a, b = (Path(scratch) / name for name in ("candidate.epub", "control.epub"))

            for file, style in ((a, "场记"), (b, "rehearsal")):
                build_epub(book, str(file), style=style, dramatic_script=DramaticScript(0, roles))
            with ZipFile(a) as candidate, ZipFile(b) as control:
                self.assertEqual(candidate.namelist(), control.namelist())
                for member in ("EPUB/chap_0000.xhtml", "EPUB/chap_0001.xhtml", "EPUB/nav.xhtml"):
                    self.assertEqual(candidate.read(member), control.read(member))
                chapter = ET.fromstring(candidate.read("EPUB/chap_0000.xhtml"))
                intro, scene, closing = list(chapter.find(".//*[@class='chapter-body']"))
                self.assertEqual([intro.text, closing.text], [lead, tail])
                self.assertEqual(len(scene), len(roles))
                for node, role in zip(scene, roles):
                    if isinstance(role, ScriptSpeech):
                        self.assertEqual([p.get("class") for p in node], ["script-cue", "script-speech"])
                        self.assertEqual(node[0].findtext("{*}strong"), role.cue)
                        self.assertEqual(node[1].text, role.speech)
                    else:
                        self.assertEqual(node.get("class"), "script-stage")
                        self.assertEqual(node.text, role.text)
                css = candidate.read("EPUB/style/main.css").decode()
                self.assertIn("div.abf-script .dramatic-script > .script-turn {\n  display: block;", css)
                self.assertIn("border-block: thin solid currentColor", css)
                self.assertIn("@media screen and (min-width: 47em), print", css)
                self.assertIn("margin-inline-start: 24%", css)
                self.assertNotIn("margin-inline-start: 24%", control.read("EPUB/style/main.css").decode())
