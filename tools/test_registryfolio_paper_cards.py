from hashlib import sha256
import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.reference_table import load_reference_table
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

SOURCE = Path(__file__).resolve().parents[1] / "docs" / "REGISTRYFOLIO-PAPER-CARDS.txt"
STYLES = ("registryfolio", "literary")


def proof(root):
    original = SOURCE.read_bytes()
    source = root / "paper-cards.txt"
    source.write_bytes(original)
    lines = [line for line in original.decode("utf8").splitlines() if line]
    caption = lines[3]
    header, *rows = [line.split(" | ") for line in lines[4:8]]
    table_path = root / "reference-table.json"
    table_path.write_text(json.dumps({"chapter_index": 0, "caption": caption,
        "header": header, "rows": rows}, ensure_ascii=False, indent=2) + "\n", encoding="utf8")
    table = load_reference_table(table_path)
    pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))
    books = {}
    for style in STYLES:
        result = pipeline.run(str(source), PipelineOptions(output_dir=str(root / style),
            style=style, cover=False, llm=False, correct_level=0, font_embed="none",
            use_cache=False, reference_table=table, page_ornament="none"))
        assert result.success and result.epub_check["ok"], result.message
        books[style] = Path(result.output_files["epub"])
    with ZipFile(books["registryfolio"]) as candidate, ZipFile(books["literary"]) as control:
        assert candidate.namelist() == control.namelist()
        same = [name for name in candidate.namelist() if candidate.read(name) == control.read(name)]
        diff = [name for name in candidate.namelist() if name not in same]
        stamp = "EPUB/content.opf" in diff
        if stamp:
            pattern = rb'(<meta property="dcterms:modified">)[0-9TZ:\-]+(</meta>)'
            left, nl = re.subn(pattern, rb"\1TIMESTAMP\2", candidate.read("EPUB/content.opf"))
            right, nr = re.subn(pattern, rb"\1TIMESTAMP\2", control.read("EPUB/content.opf"))
            assert nl == nr == 1 and left == right
            diff.remove("EPUB/content.opf")
        assert diff == ["EPUB/style/main.css"], diff
        first = ET.fromstring(candidate.read("EPUB/chap_0000.xhtml"))
        body = first.find(".//*[@class='chapter-body']")
        before, exhibit, after = body
        assert before.text == lines[2] and after.text == lines[8]
        assert exhibit.get("class") == "abf-reference-table"
        assert exhibit.findtext("{*}caption") == caption
        heads = exhibit.findall("{*}thead/{*}tr/{*}th")
        assert [el.text for el in heads] == header and all(el.get("scope") == "col" for el in heads)
        exhibited_rows = exhibit.findall("{*}tbody/{*}tr")
        assert len(exhibited_rows) == 3
        for row, expected in zip(exhibited_rows,rows,strict=True):
            assert [node.tag.rsplit("}",1)[-1] for node in row] == ["th","td"]
            assert row[0].get("scope") == "row"
            assert ["".join(node.itertext()) for node in row] == expected
        assert exhibited_rows[0].find(".//{*}wbr") is not None
        for idx, offset in ((1,9),(2,11)):
            ordinary = ET.fromstring(candidate.read(f"EPUB/chap_{idx:04}.xhtml"))
            assert ordinary.find(".//{*}table") is None
            assert ordinary.find(".//{*}h1").text == lines[offset]
            assert ordinary.find(".//{*}p").text == lines[offset+1]
        css = {style: archive.read(diff[0]) for style,archive in zip(STYLES,(candidate,control),strict=True)}
        marker = b".chapter-body > p { max-width:34em;"
        assert marker in css["registryfolio"] and marker not in css["literary"]
        assert b".chapter-body .abf-reference-table {" in css["registryfolio"]
    evidence = {"source_sha256": sha256(original).hexdigest(),
        "reference_table_sha256": sha256(table_path.read_bytes()).hexdigest(), "synthetic": True,
        "active_chapter": 0, "ordinary_chapters": [1,2], "exact_rows": 3, "column_headers": 2,
        "same_payload_members": same, "differing_members": diff, "opf_wall_clock_delta": stamp,
        "native_structure_ok": True, "browser_verified": False, "device_verified": False,
        "publication_approved": False,
        "styles": {style: {"artifact_sha256": sha256(book.read_bytes()).hexdigest(),
                           "main_css_sha256": sha256(css[style]).hexdigest()} for style,book in books.items()}}
    (root / "structure-evidence.json").write_text(json.dumps(evidence, indent=2) + "\n", encoding="utf8")
    return books, evidence


class RegistryFolioPaperCardsTest(unittest.TestCase):
    def test_independent_paper_card_catalogue_is_exact_native_table(self):
        with TemporaryDirectory() as tmp:
            _, evidence = proof(Path(tmp))
            self.assertEqual(evidence["differing_members"], ["EPUB/style/main.css"])
            self.assertTrue(evidence["synthetic"])
            self.assertFalse(evidence["publication_approved"])
