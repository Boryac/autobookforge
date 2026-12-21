"""Archive evidence for a chronological gazetteer, not a preset certificate.

The authored year groups and distinct dates must remain legible without CSS.
These dates are literal source text, not verified or normalized calendar dates.
"""

from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


_RECORDS = (
    ("甲辰年（虚构）", "巡堤登记", "二月初四。", "东堤重画第一道水痕，记于木尺下端。"),
    ("甲辰年（虚构）", "复核记录", "二月初六。", "旧尺仍在，暂不折算水位。"),
    ("乙巳年（虚构）", "巡堤登记", "三月初二。", "东堤旧尺已换，新尺与往年不可直接对读。"),
    ("乙巳年（虚构）", "复核记录", "三月初五。", "新尺刻线复点，仍须保留旧年原记录。"),
)


class AnnalsArchiveTest(unittest.TestCase):
    def test_year_groups_disambiguate_repeated_entry_titles_in_both_writing_mode_archives(self):
        book = BookSplit("东堤纪事", [
            Chapter(i, title, date + "\n" + record, level=2, volume_title=year)
            for i, (year, title, date, record) in enumerate(_RECORDS)
        ])
        expected_links = [f"chap_{i:04d}.xhtml" for i in range(len(_RECORDS))]
        with TemporaryDirectory() as tmp:
            for vertical in (False, True):
                with self.subTest(vertical=vertical):
                    out = Path(tmp) / f"annals-{vertical}.epub"
                    build_epub(book, str(out), style="guoxue", title_page=False,
                               vertical=vertical, page_ornament="none")
                    with ZipFile(out) as archive:
                        nav = ET.fromstring(archive.read("EPUB/nav.xhtml")).find(".//{*}nav")
                        groups = nav.findall("{*}ol/{*}li")
                        self.assertEqual([group[0].text for group in groups], ["甲辰年（虚构）", "乙巳年（虚构）"])
                        grouped_links = [group.findall("{*}ol/{*}li/{*}a") for group in groups]
                        self.assertEqual([[entry.get("href") for entry in items] for items in grouped_links],
                                         [expected_links[:2], expected_links[2:]])
                        links = [link for items in grouped_links for link in items]
                        self.assertEqual([link.text for link in links], [r[1] for r in _RECORDS])
                        self.assertEqual([link.get("href") for link in links], expected_links)
                        package = ET.fromstring(archive.read("EPUB/content.opf"))
                        manifest = {item.get("id"): item.get("href") for item in package.findall("{*}manifest/{*}item")}
                        spine = [manifest[ref.get("idref")] for ref in package.findall("{*}spine/{*}itemref")]
                        self.assertEqual([href for href in spine if href.startswith("chap_")], expected_links)
                        for href, (_, title, date, record) in zip(expected_links, _RECORDS):
                            chapter = ET.fromstring(archive.read("EPUB/" + href))
                            heading = chapter.find(".//{*}h1")
                            self.assertEqual(heading.text, title)
                            body = chapter.findall(".//{*}div[@class='chapter-body']/{*}p")
                            self.assertEqual([p.text for p in body], [date, record])
                            wrapper = chapter.find("{*}body/{*}div")
                            self.assertEqual("abf-vertical" in wrapper.get("class", "").split(), vertical)
