from hashlib import sha256
import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from make_chapter_texture import render_texture

SOURCE = Path(__file__).resolve().parents[1] / "docs" / "ATLASFOLIO-FERRY-REGISTER.txt"
STYLES = ("atlasfolio", "literary")
ART = "c76f1ee0db791cf791edfa50345b7e83ec25a0221b3d4f7359d8921c6610e846"
ALT = "浅色底上的深色版画，三道石桥拱从左向右渐小，桥下有倒影。"
CAPTION = "图一｜旧渡口地形示意。三道桥孔比例为虚构，不能据图推断具体水位或年代。画面边缘没有记录对岸码头。原图：AutoBookForge 程序绘制版画。"


def proof(root):
    original = SOURCE.read_bytes()
    source = root / "ferry-register.txt"
    source.write_bytes(original)
    rows = [line for line in original.decode("utf-8").splitlines() if line]
    image = render_texture("stone-arch-engraving")
    assert sha256(image).hexdigest() == ART
    art = root / "stone-arch-engraving.png"
    art.write_bytes(image)
    fig_path = root / "figure.json"
    fig_path.write_text(json.dumps({"chapter_index": 0, "chapter_title": rows[1],
        "placement": "chapter_opener", "png": art.name, "sha256": ART,
        "alt": ALT, "caption": CAPTION}, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    spec = load_inline_figure(fig_path)
    pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))
    books = {}
    for style in STYLES:
        result = pipeline.run(str(source), PipelineOptions(output_dir=str(root / style),
            style=style, cover=False, llm=False, correct_level=0, font_embed="none",
            use_cache=False, inline_figure=spec, page_ornament="none"))
        assert result.success and result.epub_check["ok"], result.message
        books[style] = Path(result.output_files["epub"])
    with ZipFile(books["atlasfolio"]) as candidate, ZipFile(books["literary"]) as control:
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
        assert candidate.read("EPUB/images/figure-001.png") == image
        first = ET.fromstring(candidate.read("EPUB/chap_0000.xhtml"))
        opener = next(node for node in first.iter() if "abf-chapter-opener" in node.get("class", "").split())
        title, figure, body = opener
        assert [n.tag.rsplit("}",1)[-1] for n in opener] == ["h1","figure","div"]
        assert title.text == rows[1] and opener.get("class").startswith("abf-indent-")
        assert [n.tag.rsplit("}",1)[-1] for n in figure] == ["img","figcaption"]
        assert figure[0].get("alt") == ALT and figure[1].text == CAPTION
        assert [node.text for node in body.findall("{*}p")] == rows[2:4]
        for idx, line in ((1,4),(2,6)):
            normal = ET.fromstring(candidate.read(f"EPUB/chap_{idx:04}.xhtml"))
            assert normal.find(".//{*}figure") is None
            assert normal.find(".//{*}h1").text == rows[line]
            assert normal.find(".//{*}p").text == rows[line+1]
        css = {style: archive.read(diff[0]) for style, archive in zip(STYLES,(candidate,control),strict=True)}
        marker = b"grid-template-columns: minmax(0, 3fr) minmax(0, 1fr)"
        assert marker in css["atlasfolio"] and marker not in css["literary"]
        native_css = css["atlasfolio"]
        assert b"@container abf-atlas-chapter (min-width: 42em)" in native_css
        assert b"@container abf-atlas-chapter" not in css["literary"]
        image_rules = re.findall(rb"(?:figure\.abf-chapter-figure (?:> )?img)\s*\{([^}]+)\}", native_css)
        assert image_rules and any(b"max-height: 640px;" in rule for rule in image_rules)
        assert not any(re.search(rb"(?:^|;)\s*width\s*:\s*100%", rule) for rule in image_rules)

    evidence = {"source_sha256": sha256(original).hexdigest(), "original_art_sha256": ART,
        "figure_manifest_sha256": sha256(fig_path.read_bytes()).hexdigest(),
        "authored_figure_order": ["title","art","caption","prose"], "active_chapter": 0,
        "ordinary_chapters": [1,2], "same_payload_members": same, "differing_members": diff,
        "opf_wall_clock_delta": stamp, "native_structure_ok": True, "browser_verified": False,
        "device_verified": False, "publication_approved": False,
        "styles": {style: {"artifact_sha256": sha256(book.read_bytes()).hexdigest(),
                           "main_css_sha256": sha256(css[style]).hexdigest()} for style,book in books.items()}}
    (root / "structure-evidence.json").write_text(json.dumps(evidence, indent=2) + "\n", encoding="utf-8")
    return books, evidence


class AtlasFolioFerryRegisterTest(unittest.TestCase):
    def test_independent_ferry_register_preserves_plate_caption_and_prose(self):
        with TemporaryDirectory() as tmp:
            _, evidence = proof(Path(tmp))
            self.assertEqual(evidence["differing_members"], ["EPUB/style/main.css"])
            self.assertFalse(evidence["publication_approved"])
