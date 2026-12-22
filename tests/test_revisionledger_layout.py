from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import build_epub, normalize_style, style_choices
from autobookforge.core.public_edition_history import EditionEntry, PublicEditionHistory
from autobookforge.core.splitter import BookSplit, Chapter


class RevisionLedgerLayoutTest(unittest.TestCase):
    def test_public_editions_keep_source_order_with_a_real_date_and_changes_grid(self):
        book = BookSplit("校本", [Chapter(0, "初见", "原稿无删节。")])
        entries = (EditionEntry("初版", "2025-03-01", ("保留原注 & 别字。",)),
                   EditionEntry("修订校读版", "2026-06-15",
                                ("补录纸页 <边注>。", "改正目录条目。")))
        history = PublicEditionHistory(True, entries)
        self.assertEqual(normalize_style("版纪"), "revisionledger")
        self.assertIn({"id": "revisionledger", "label": "版纪（候选）", "file": "revisionledger.css"}, style_choices())
        with TemporaryDirectory() as scratch:
            a, b = (Path(scratch) / name for name in ("candidate.epub", "control.epub"))

            for file, style in ((a, "版纪"), (b, "guoxue")):
                build_epub(book, str(file), style=style, public_edition_history=history)
            with ZipFile(a) as candidate, ZipFile(b) as control:
                self.assertEqual(candidate.namelist(), control.namelist())
                for member in ("EPUB/chap_0000.xhtml", "EPUB/abf-edition-history.xhtml", "EPUB/nav.xhtml"):
                    self.assertEqual(candidate.read(member), control.read(member))
                history_page = ET.fromstring(candidate.read("EPUB/abf-edition-history.xhtml"))
                rows = history_page.findall(".//{*}section/{*}ol/{*}li")
                self.assertEqual(len(rows), 2)
                for row, entry in zip(rows, entries):
                    version, date, changes = list(row)
                    self.assertEqual(version.text, entry.version)
                    self.assertEqual(date.text, entry.date)
                    self.assertEqual(tuple(item.text for item in changes), entry.changes)
                nav = ET.fromstring(candidate.read("EPUB/nav.xhtml"))
                self.assertEqual(nav.findall(".//{*}a")[-1].get("href"), "abf-edition-history.xhtml")
                opf = ET.fromstring(candidate.read("EPUB/content.opf"))
                self.assertEqual(opf.findall(".//{*}spine/{*}itemref")[-1].get("idref"), "abf_edition_history")
                css = candidate.read("EPUB/style/main.css").decode()
                for marker in ("min-width: 46em", "grid-template-columns: minmax(0, 11em) minmax(0, 1fr)",
                               "grid-row: 1 / 3", "section.abf-edition-history > ol > li:last-child"):
                    self.assertIn(marker, css)
                    self.assertNotIn(marker, control.read("EPUB/style/main.css").decode())
