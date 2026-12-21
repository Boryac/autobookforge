from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.annals import AnnalRecord
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class AnnalsRecordTest(unittest.TestCase):
    def test_authored_roles_in_actual_archive(self):
        row = AnnalRecord(0, "二月初四", "东堤换尺。", "按：旧尺不得折算。")
        source = "卷前说明。\n二月初四\n东堤换尺。\n按：旧尺不得折算。\n卷后说明。"
        book = BookSplit("东堤纪事", [Chapter(0, "巡堤登记", source)])
        with TemporaryDirectory() as tmp:
            out = Path(tmp) / "annals.epub"
            build_epub(book, str(out), annal_record=row, title_page=False)
            with ZipFile(out) as archive:
                root = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                css = archive.read("EPUB/style/main.css").decode()
            children = list(root.find(".//{*}div[@class='chapter-body']"))
            self.assertEqual([el.tag.split("}")[-1] for el in children], ["p", "article", "p"])
            fields = list(children[1])
            self.assertEqual([el.tag.split("}")[-1] for el in fields], ["header", "p", "aside"])
            self.assertEqual([el.text for el in fields], [row.date, row.record, row.editorial_note])
            self.assertEqual(children[0].text, "卷前说明。")
            self.assertEqual(children[2].text, "卷后说明。")
            self.assertIn(".annal-entry", css)
            self.assertIn("@media (min-width: 40em)", css)

    def test_stale_and_ambiguous_rows_fail_before_writes(self):
        row = AnnalRecord(0, "二月初四", "东堤换尺。", "按：旧尺不得折算。")
        snippet = "\n".join((row.date, row.record, row.editorial_note))
        with TemporaryDirectory() as tmp:
            out = Path(tmp) / "not-created" / "annals.epub"
            for source in (snippet.replace(row.record, "内容已变。"), snippet + "\n" + snippet):
                book = BookSplit("东堤纪事", [Chapter(0, "巡堤登记", source)])
                with self.assertRaises(ValueError):
                    build_epub(book, str(out), annal_record=row)
                self.assertFalse(out.parent.exists())
