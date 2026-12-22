from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_procedure import AuthoredProcedure, expected_authored_procedure_rows
from autobookforge.core.epub_builder import build_epub, normalize_style, style_choices
from autobookforge.core.splitter import BookSplit, Chapter


class LabWorksheetLayoutTest(unittest.TestCase):
    def test_exact_procedure_panels_and_optional_fallback_match_stepmanual_source(self):
        self.assertEqual(normalize_style("实验单"), "labworksheet")
        self.assertIn({"id": "labworksheet", "label": "实验单（候选）", "file": "labworksheet.css"}, style_choices())
        with TemporaryDirectory() as scratch:
            for label, preparation, caution in (("full", ("空白卡片 & 尺子。",), "勿覆盖原始记录。"),
                                                 ("core", (), None)):
                with self.subTest(label=label):
                    spec = AuthoredProcedure(0, "页边测量", preparation,
                                             ("量出页边空白。", "按顺序录入 <数值>。"),
                                             "核对两次读数。", caution)
                    chapter = Chapter(0, "实习记录", "\n".join(("这是编者说明。",
                                      *expected_authored_procedure_rows(spec), "保存副本。")))
                    book = BookSplit("装帧实习", [chapter])
                    a, b = (Path(scratch) / f"{label}-{name}" for name in ("candidate.epub", "control.epub"))
                    for file, style in ((a, "实验单"), (b, "stepmanual")):
                        build_epub(book, str(file), style=style, authored_procedure=spec)
                    with ZipFile(a) as candidate, ZipFile(b) as control:
                        self.assertEqual(candidate.namelist(), control.namelist())
                        for member in ("EPUB/chap_0000.xhtml", "EPUB/nav.xhtml"):
                            self.assertEqual(candidate.read(member), control.read(member))
                        page = ET.fromstring(candidate.read("EPUB/chap_0000.xhtml"))
                        intro, worksheet, closing = list(page.find(".//*[@class='chapter-body']"))
                        self.assertEqual([intro.text, closing.text], ["这是编者说明。", "保存副本。"])
                        self.assertEqual(worksheet[0].text, spec.title)
                        self.assertEqual(worksheet.get("aria-labelledby"), worksheet[0].get("id"))
                        names = (("preparation",) if preparation else ()) + ("steps", "verification")
                        if caution:
                            names += ("caution",)
                        self.assertEqual([p.get("class") for p in worksheet[1:]],
                                         [f"abf-procedure-{n}" for n in names])
                        self.assertEqual([li.text for li in worksheet.findall(".//{*}ol/{*}li")], list(spec.steps))
                        self.assertEqual([li.text for li in worksheet.findall(".//{*}ul/{*}li")], list(preparation))
                        self.assertEqual(worksheet.findtext("./*[@class='abf-procedure-verification']/{*}p"),
                                         spec.verification)
                        self.assertEqual(worksheet.findtext("./{*}aside/{*}p"), caution)
                        css = candidate.read("EPUB/style/main.css").decode()
                        for marker in ("grid-template-columns: minmax(0, 2fr) minmax(0, 3fr)",
                                       ".abf-procedure-preparation + .abf-procedure-steps",
                                       ".abf-procedure-verification:not(:last-child)",
                                       "@media screen and (min-width: 48em)"):
                            self.assertIn(marker, css)
                            self.assertNotIn(marker, control.read("EPUB/style/main.css").decode())
