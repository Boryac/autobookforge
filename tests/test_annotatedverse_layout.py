from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_verse import AuthoredVerse
from autobookforge.core.epub_builder import build_epub, normalize_style, style_choices
from autobookforge.core.scholarly_note import ScholarlyNote
from autobookforge.core.splitter import BookSplit, Chapter


class AnnotatedVerseLayoutTest(unittest.TestCase):
    def test_paired_stanzas_do_not_change_lines_order_or_linked_apparatus(self):
        stanzas = (("溪云傍石起", "疏竹向灯斜"),
                   ("潮回孤棹静", "月过一窗纱"),
                   ("此地曾同坐", "闻钟不见花"))
        anchor = "点校本保留了原稿的用字。"
        prose = "案头另有一页手记。"
        rows = (anchor, *(line for stanza in stanzas for line in stanza), prose)
        book = BookSplit("听钟", [Chapter(0, "溪亭", "\n".join(rows))])
        note = ScholarlyNote(0, anchor, "一", "手稿在末句旁另记一字。")
        self.assertEqual(normalize_style("诗注"), "annotatedverse")
        self.assertIn({"id": "annotatedverse", "label": "诗注（候选）", "file": "annotatedverse.css"}, style_choices())
        with TemporaryDirectory() as scratch:
            paths = [Path(scratch) / name for name in ("candidate.epub", "control.epub")]

            for path, style in zip(paths, ("诗注", "versefolio")):
                build_epub(book, str(path), style=style,
                           authored_verse=AuthoredVerse(0, stanzas), scholarly_note=note)
            with ZipFile(paths[0]) as candidate, ZipFile(paths[1]) as control:
                self.assertEqual(candidate.namelist(), control.namelist())
                for member in ("EPUB/chap_0000.xhtml", "EPUB/nav.xhtml"):
                    self.assertEqual(candidate.read(member), control.read(member))
                css = candidate.read("EPUB/style/main.css").decode()
                for text in ("@container abf-annotated-verse (min-width: 42em)", "repeat(2, minmax(0, 1fr))",
                             ":last-child:nth-child(odd)", "grid-column: 1 / -1",
                             "aside.footnote[role=\"doc-footnote\"]", "break-inside: avoid"):
                    self.assertIn(text, css)
                    if text in ("repeat(2, minmax(0, 1fr))", ":last-child:nth-child(odd)"):
                        self.assertNotIn(text, control.read("EPUB/style/main.css").decode())
                chapter = ET.fromstring(candidate.read("EPUB/chap_0000.xhtml"))
                start, verse, end, aside = list(chapter.find(".//*[@class='chapter-body']"))
                self.assertEqual(start.text, anchor + " ")
                self.assertEqual(end.text, prose)
                self.assertEqual(len(verse), 3)
                for node, lines in zip(verse, stanzas):
                    self.assertEqual(node.get("class"), "verse-stanza")
                    self.assertEqual(tuple(span.text for span in node.findall("{*}span")), lines)
                    self.assertEqual(len(node.findall("{*}br")), len(lines) - 1)
                forward = start.find(".//{*}a")
                backward = aside.find(".//*[@class='footnote-back']")
                self.assertEqual(forward.get("role"), "doc-noteref")
                self.assertEqual(aside.get("role"), "doc-footnote")
                self.assertEqual(forward.get("href"), "#" + aside.get("id"))
                self.assertEqual(backward.get("href"), "#" + forward.get("id"))
                self.assertIn(note.note, "".join(aside.itertext()))
