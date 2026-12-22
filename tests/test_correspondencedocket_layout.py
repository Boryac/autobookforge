from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_letter import AuthoredLetter, authored_letter_rows
from autobookforge.core.epub_builder import build_epub, normalize_style, style_choices
from autobookforge.core.splitter import BookSplit, Chapter


class CorrespondenceDocketLayoutTest(unittest.TestCase):
    def test_long_folded_letter_and_short_fallback_keep_literal_correspondence(self):
        self.assertEqual(normalize_style("函展"), "correspondencedocket")
        self.assertIn({"id": "correspondencedocket", "label": "函展（候选）", "file": "correspondencedocket.css"}, style_choices())
        paragraphs = ("窗外的潮声敲着老屋，漆过的桌面留一点浅光。" * 3,
                      "渡口的船最晚白日回返，我已将另两封信交给船夫。" * 4,
                      "旧账上写的是 <水桥> & 北巷，不可移作新地名。" * 5,
                      "信中纸页有缺，我暂只记到水落时分。" * 4)
        with TemporaryDirectory() as scratch:
            for label, body in (("spread", paragraphs), ("brief", paragraphs[:1])):
                with self.subTest(label=label):
                    spec = AuthoredLetter(0, "乙酉九月十三", "桥北小妹：", body, "临水兄手书")
                    lead, tail = "校者附记：原稿收于书箧。", "以下为另一札附注。"
                    rows = (lead, *authored_letter_rows(spec), tail)
                    book = BookSplit("旧函", [Chapter(0, "渡口书信", "\n".join(rows)),
                                             Chapter(1, "附页", "编校记录。")])
                    a, b = (Path(scratch) / f"{label}-{name}.epub" for name in ("candidate", "control"))
                    for path, style in ((a, "函展"), (b, "letterdesk")):
                        build_epub(book, str(path), style=style, authored_letter=spec)
                    with ZipFile(a) as candidate, ZipFile(b) as control:
                        self.assertEqual(candidate.namelist(), control.namelist())
                        for member in ("EPUB/chap_0000.xhtml", "EPUB/chap_0001.xhtml", "EPUB/nav.xhtml"):
                            self.assertEqual(candidate.read(member), control.read(member))
                        page = ET.fromstring(candidate.read("EPUB/chap_0000.xhtml"))
                        before, letter, after = list(page.find(".//*[@class='chapter-body']"))
                        self.assertEqual([before.text, after.text], [lead, tail])
                        self.assertEqual(letter.get("aria-label"), "书信")
                        self.assertEqual([p.text for p in letter.findall(".//{*}p")], list(authored_letter_rows(spec)))
                        self.assertEqual(sum(1 for p in letter[2].iter() if p.tag.endswith("}p")), len(body))
                        css = candidate.read("EPUB/style/main.css").decode()
                        for marker in ("min-width: 56em", ".abf-letter-body:has(> p:nth-child(3))",
                                       "column-width: 18em", "column-rule: thin solid currentColor",
                                       ".abf-letter-salutation { grid-column: 2; }"):
                            self.assertIn(marker, css)
                            self.assertNotIn(marker, control.read("EPUB/style/main.css").decode())
