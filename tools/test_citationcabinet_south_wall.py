from hashlib import sha256
import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_bibliography import parse_authored_bibliography
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

SOURCE = Path(__file__).resolve().parents[1] / "docs" / "CITATIONCABINET-SOUTH-WALL.txt"
STYLES = ("citationcabinet", "referencefolio")
RECORDS = (
    ("[窗01]", "《南窗开合卡》，虚构材料 A。纸卡背面仅记开窗次序。", ((0,2),)),
    ("[计02]", "《蓝字清点卡》，虚构材料 B。原件留痕，包括折痕、一道裂口和两次未经复核的铅笔抄写。", ((0,3),(1,5))),
    ("[带03]", "《未署时的比较纸带》，虚构材料 C；日期栏空白。", ((1,6),)),
    ("[簿04]", "《末班交接簿》，虚构材料 D，末页。", ((2,8),)),
)


def proof(root):
    original = SOURCE.read_bytes()
    book = root / "south-wall.txt"
    book.write_bytes(original)
    lines = [line for line in original.decode("utf8").splitlines() if line]
    entries = [{"marker": marker, "reference": record, "citations":
        [{"chapter_index": chapter, "paragraph": lines[line]} for chapter,line in positions]}
        for marker,record,positions in RECORDS]
    manifest = root / "bibliography.json"
    manifest.write_text(json.dumps({"schema": "autobookforge.authored-bibliography.v1",
        "entries": entries}, ensure_ascii=False, indent=2) + "\n", encoding="utf8")
    selection = parse_authored_bibliography(manifest.read_bytes())
    pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))
    books = {}
    for style in STYLES:
        result = pipeline.run(str(book), PipelineOptions(output_dir=str(root / style),
            style=style, cover=False, llm=False, correct_level=0, font_embed="none",
            use_cache=False, authored_bibliography=selection, page_ornament="none"))
        assert result.success and result.epub_check["ok"], result.message
        books[style] = Path(result.output_files["epub"])
    with ZipFile(books[STYLES[0]]) as candidate, ZipFile(books[STYLES[1]]) as control:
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
        leaf = "abf-bibliography.xhtml"
        bibliography = ET.fromstring(candidate.read("EPUB/" + leaf))
        rows = bibliography.findall(".//*[@role='doc-bibliography']/{*}ul/{*}li")
        assert len(rows) == 4
        chapters = {f"chap_{i:04}.xhtml": ET.fromstring(candidate.read(f"EPUB/chap_{i:04}.xhtml")) for i in range(3)}
        for row, entry in zip(rows,entries,strict=True):
            assert row.findtext("{*}p/{*}span[@class='abf-bibliography-text']") == entry["reference"]
            assert row.findtext("{*}p/{*}span[@class='abf-bibliography-marker']") == entry["marker"]
            backs = row.findall("{*}ul/{*}li/{*}a")
            for back,citation in zip(backs,entry["citations"],strict=True):
                chapter, anchor = back.get("href").split("#")
                assert chapter == f"chap_{citation['chapter_index']:04}.xhtml"
                body = chapters[chapter].find(".//*[@class='chapter-body']")
                paragraphs = [p for p in body.findall("{*}p") if "".join(p.itertext()) == citation["paragraph"]]
                assert len(paragraphs) == 1
                forward = paragraphs[0].find(f".//*[@id='{anchor}']")
                assert forward.text == entry["marker"] and forward.get("href") == leaf + "#" + row.get("id")
        nav = ET.fromstring(candidate.read("EPUB/nav.xhtml"))
        assert sum(a.get("href") == leaf for a in nav.findall(".//{*}a")) == 1
        css = {style: archive.read(diff[0]) for style,archive in zip(STYLES,(candidate,control),strict=True)}
        marker = b"grid-template-columns: repeat(2, minmax(0, 1fr));"
        assert marker in css[STYLES[0]] and marker not in css[STYLES[1]]
    evidence = {"source_sha256": sha256(original).hexdigest(), "bibliography_sha256": sha256(manifest.read_bytes()).hexdigest(),
        "synthetic": True, "chapter_count": 3, "exact_complete_records": 4, "exact_reciprocal_links": 5,
        "same_payload_members": same, "differing_members": diff, "opf_wall_clock_delta": stamp,
        "native_structure_ok": True, "browser_verified": False, "device_verified": False, "publication_approved": False,
        "styles": {style: {"artifact_sha256": sha256(path.read_bytes()).hexdigest(),
                            "main_css_sha256": sha256(css[style]).hexdigest()} for style,path in books.items()}}
    (root / "structure-evidence.json").write_text(json.dumps(evidence, indent=2) + "\n", encoding="utf8")
    return books,evidence


class CitationCabinetSouthWallTest(unittest.TestCase):
    def test_independent_citation_cabinet_preserves_roles_records_and_exact_links(self):
        with TemporaryDirectory() as tmp:
            _, evidence = proof(Path(tmp))
            self.assertEqual(evidence["exact_reciprocal_links"], 5)
            self.assertEqual(evidence["differing_members"], ["EPUB/style/main.css"])
            self.assertFalse(evidence["publication_approved"])
