import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_bibliography import parse_authored_bibliography
from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class CitationCabinetLayoutTest(unittest.TestCase):
    def test_complete_records_not_marker_columns_in_same_source_epub(self):
        references = ["One full & uneven record " + "very-long-catalogue-marker" * 15,
                      "Two. <Named> record.", "Three. A shorter record."]
        paragraphs = ["Visible [A] in the opening.", "Citation [B] follows.",
                      "Return to [A] in the second chapter.", "Final citation [C]."]
        declaration = {
            "schema": "autobookforge.authored-bibliography.v1",
            "entries": [
                {"marker": marker, "reference": reference, "citations": [
                    {"chapter_index": i // 2, "paragraph": paragraphs[i]} for i in indexes]}
                for marker, reference, indexes in zip(("[A]", "[B]", "[C]"), references, ((0, 2), (1,), (3,)))
            ],
        }
        selection = parse_authored_bibliography(json.dumps(declaration).encode())
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            source = d / "field.txt"
            source.write_text("\n\n".join(["\u7b2c\u4e00\u7ae0 Field", *paragraphs[:2],
                                         "\u7b2c\u4e8c\u7ae0 Review", *paragraphs[2:]]), encoding="utf8")
            pipe = AutoBookPipeline(cache_dir=str(d / "cache"))

            def run(style):
                result = pipe.run(str(source), PipelineOptions(output_dir=str(d / style), style=style,
                                  cover=False, correct_level=0, font_embed="none", use_cache=False,
                                  authored_bibliography=selection))
                self.assertTrue(result.success, result.message)
                self.assertTrue(result.epub_check["ok"])
                return result.output_files["epub"]

            self.assertEqual(normalize_style("\u5f15\u8bc1\u5323"), "citationcabinet")
            self.assertIn({"id": "citationcabinet", "label": "\u5f15\u8bc1\u5323\uff08\u5019\u9009\uff09",
                           "file": "citationcabinet.css"}, style_choices())
            candidate = run("citationcabinet")
            with ZipFile(candidate) as cabinet, ZipFile(run("referencefolio")) as folio:
                self.assertEqual(cabinet.namelist(), folio.namelist())
                for member in cabinet.namelist():
                    if member.endswith(".xhtml"):
                        self.assertEqual(cabinet.read(member), folio.read(member))
                root = ET.fromstring(cabinet.read("EPUB/abf-bibliography.xhtml"))
                head = root.find("{*}head")
                for link in head.findall("{*}link[@rel='stylesheet']"):
                    head.remove(link)
                rows = root.findall(".//*[@role='doc-bibliography']/{*}ul/{*}li")
                self.assertEqual([row.findtext("{*}p/{*}span[@class='abf-bibliography-text']") for row in rows],
                                 references)
                for row, entry in zip(rows, declaration["entries"], strict=True):
                    self.assertEqual(row.findtext("{*}p/{*}span[@class='abf-bibliography-marker']"), entry["marker"])
                    for backlink, citation in zip(row.findall("{*}ul/{*}li/{*}a"), entry["citations"], strict=True):
                        leaf, anchor = backlink.get("href").split("#")
                        chapter = ET.fromstring(cabinet.read("EPUB/" + leaf))
                        self.assertEqual(chapter.find(f".//*[@id='{anchor}']").get("href"),
                                         "abf-bibliography.xhtml#" + row.get("id"))
                        self.assertEqual(leaf, f"chap_{citation['chapter_index']:04d}.xhtml")
                css = cabinet.read("EPUB/style/main.css")
                self.assertIn(b"section.abf-bibliography > ul {\n      display: grid;", css)
                self.assertIn(b"grid-auto-flow: row;", css)
                self.assertIn(b"grid-template-columns: repeat(2, minmax(0, 1fr));", css)
                self.assertNotIn(b"grid-template-columns: minmax(0, 1fr) minmax(0, 3fr);", css)
