from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_chat import AuthoredChat, ChatTurn, authored_chat_rows
from autobookforge.core.authored_composition import AUTHORED_COMPOSITION_V2, AuthoredComposition, CompositionPlacement
from autobookforge.core.authored_sidenote import AuthoredSidenote
from autobookforge.core.epub_builder import build_epub, normalize_style, style_choices
from autobookforge.core.splitter import BookSplit, Chapter


class TranscriptFolioLayoutTest(unittest.TestCase):
    def test_operand_lanes_preserve_exact_dialogue_turns_and_adjacent_linked_note(self):
        self.assertEqual(normalize_style("对录"), "transcriptfolio")
        self.assertIn({"id": "transcriptfolio", "label": "对录（候选）", "file": "transcriptfolio.css"}, style_choices())
        turns = (ChatTurn("渡口看守", "钥匙在 <旧匣> 中。", "left"),
                 ChatTurn("访客", "我先找门牌。", "right"),
                 ChatTurn("访客", "看见了两行字 & 一道刻痕。", "right"),
                 ChatTurn("渡口看守", "把原话一并记在记录上。", "left"))
        chat = AuthoredChat(0, turns)
        source, note = "记录随附一条来源说明。", "第一句转录自此页手稿。"
        margin = AuthoredSidenote(0, source, note)
        title = "渡口记录"
        composition = AuthoredComposition((CompositionPlacement(title, chat), CompositionPlacement(title, margin)),
                                          AUTHORED_COMPOSITION_V2)
        intro = "这是一页访谈前记。"
        book = BookSplit("旧录", [Chapter(0, title, "\n".join((intro, *authored_chat_rows(chat), source, note)))])
        with TemporaryDirectory() as scratch:
            a, b = (Path(scratch) / f"{name}.epub" for name in ("candidate", "control"))
            for path, style in ((a, "对录"), (b, "taleschat")):
                build_epub(book, str(path), style=style, authored_composition=composition)
            with ZipFile(a) as candidate, ZipFile(b) as control:
                self.assertEqual(candidate.namelist(), control.namelist())
                for member in ("EPUB/chap_0000.xhtml", "EPUB/nav.xhtml"):
                    self.assertEqual(candidate.read(member), control.read(member))
                page = ET.fromstring(candidate.read("EPUB/chap_0000.xhtml"))
                before, transcript, aside_pair = list(page.find(".//*[@class='chapter-body']"))
                self.assertEqual(before.text, intro)
                self.assertEqual(transcript.get("role"), "list")
                self.assertEqual(len(transcript), len(turns))
                for row, turn in zip(transcript, turns):
                    self.assertEqual(row.get("class"), f"abf-chat-{turn.side}")
                    speaker, message = list(row[0])
                    self.assertEqual(speaker.findtext("{*}strong"), turn.speaker)
                    self.assertEqual(message.text, turn.message)
                paragraph, aside = list(aside_pair)
                self.assertEqual(paragraph.text, source + " ")
                forward = paragraph.find(".//{*}a")
                backward = aside.find(".//{*}a")
                self.assertEqual(forward.get("href"), "#" + aside.get("id"))
                self.assertEqual(backward.get("href"), "#" + forward.get("id"))
                self.assertEqual(aside.get("role"), "note")
                self.assertIn(note, [p.text for p in aside])
                css = candidate.read("EPUB/style/main.css").decode()
                for marker in ("grid-template-columns: minmax(0, 1fr) minmax(0, 3fr) minmax(0, 1fr)",
                               ".abf-chat-message { grid-area: 1 / 2; }",
                               ".abf-chat-left .abf-chat-sender { grid-area: 1 / 1; }",
                               ".abf-chat-right .abf-chat-sender { grid-area: 1 / 3; }"):
                    self.assertIn(marker, css)
                    self.assertNotIn(marker, control.read("EPUB/style/main.css").decode())
