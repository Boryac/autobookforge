from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_self_check import AuthoredSelfCheck, authored_self_check_rows
from autobookforge.core.epub_builder import build_epub, normalize_style, style_choices
from autobookforge.core.splitter import BookSplit, Chapter


class ReviewWorksheetLayoutTest(unittest.TestCase):
    def test_native_registration(self):
        self.assertEqual(normalize_style("复习页"), "reviewworksheet")
        self.assertIn({"id": "reviewworksheet", "label": "复习页（候选）",
                       "file": "reviewworksheet.css"}, style_choices())

    def test_choice_grid_and_underlying_disclosure_keep_exact_quiz_semantics(self):
        choices = ("白纸", "彩色样纸 & 档案纸", "<书夹>", "画册内页", "装帧布")
        with TemporaryDirectory() as scratch:
            for label, options in (("paired", choices), ("brief", choices[:2])):
                with self.subTest(label=label):
                    spec = AuthoredSelfCheck(0, "哪一项在原始清单列明？", options, options[1],
                                             "原始清单第二行为该项。")
                    intro, end = "先完成这一道复习题。", "然后回看本章原文。"
                    rows = (intro, *authored_self_check_rows(spec), end)
                    book = BookSplit("复习", [Chapter(0, "回顾", "\n".join(rows))])
                    a, b = (Path(scratch) / f"{label}-{name}.epub" for name in ("candidate", "control"))
                    for path, style in ((a, "reviewworksheet"), (b, "practicefolio")):
                        build_epub(book, str(path), style=style, authored_self_check=spec)
                    with ZipFile(a) as candidate, ZipFile(b) as control:
                        self.assertEqual(candidate.namelist(), control.namelist())
                        for member in ("EPUB/chap_0000.xhtml", "EPUB/nav.xhtml"):
                            self.assertEqual(candidate.read(member), control.read(member))
                        page = ET.fromstring(candidate.read("EPUB/chap_0000.xhtml"))
                        before, quiz, after = list(page.find(".//*[@class='chapter-body']"))
                        self.assertEqual([before.text, after.text], [intro, end])
                        heading, listing, disclosure = list(quiz)
                        self.assertEqual(heading.text, spec.question)
                        self.assertEqual(heading.get("id"), quiz.get("aria-labelledby"))
                        self.assertTrue(listing.tag.endswith("}ol"))
                        self.assertEqual(tuple(p.text for p in listing), options)
                        self.assertIsNone(disclosure.get("open"))
                        self.assertTrue(disclosure[0].tag.endswith("}summary"))
                        self.assertEqual(tuple(p[0].tail for p in disclosure[1:]), (spec.answer, spec.explanation))
                        css = candidate.read("EPUB/style/main.css").decode()
                        for marker in ("ol:has(> li:nth-child(4))", "repeat(2, minmax(0, 1fr))",
                                       "li:last-child:nth-child(odd) { grid-column: 1 / -1; }"):
                            self.assertIn(marker, css)
                            self.assertNotIn(marker, control.read("EPUB/style/main.css").decode())
