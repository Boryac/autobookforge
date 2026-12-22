from hashlib import sha256
import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.dramatic_script_manifest import load_dramatic_script
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

SOURCE = Path(__file__).resolve().parents[1] / "docs" / "REHEARSAL-BEFORE-THE-BELL.txt"
STYLES = ("rehearsal", "literary")


def proof(root):
    original = SOURCE.read_bytes()
    source = root / "before-the-bell.txt"
    source.write_bytes(original)
    lines = [line for line in original.decode("utf8").splitlines() if line]
    roles = [{"kind": "direction", "text": lines[i]} if i in (3,8,13) else
             {"kind": "speech", "cue": lines[i], "speech": lines[i+1]}
             for i in (3,4,6,8,9,11,13)]
    script_path = root / "dramatic-script.json"
    script_path.write_text(json.dumps({"chapter_index": 0, "roles": roles},
        ensure_ascii=False, indent=2) + "\n", encoding="utf8")
    script = load_dramatic_script(script_path)

    pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))
    books = {}
    for style in STYLES:
        result = pipeline.run(str(source), PipelineOptions(output_dir=str(root / style),
            style=style, cover=False, llm=False, correct_level=0, font_embed="none",
            use_cache=False, dramatic_script=script, page_ornament="none"))
        assert result.success and result.epub_check["ok"], result.message
        books[style] = Path(result.output_files["epub"])
    with ZipFile(books["rehearsal"]) as candidate, ZipFile(books["literary"]) as control:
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
        before, stage, after = body
        assert before.text == lines[2] and after.text == lines[14]
        assert stage.get("class") == "dramatic-script" and len(stage) == len(roles)
        for node, role in zip(stage, roles, strict=True):
            if role["kind"] == "direction":
                assert node.get("class") == "script-stage" and node.text == role["text"]
                assert node.find(".//{*}strong") is None
            else:
                assert node.get("class") == "script-turn"
                assert node.find(".//{*}strong").text == role["cue"]
                assert node.find(".//*[@class='script-speech']").text == role["speech"]
        for idx, offset in ((1,15),(2,17)):
            ordinary = ET.fromstring(candidate.read(f"EPUB/chap_{idx:04}.xhtml"))
            assert ordinary.find(".//*[@class='dramatic-script']") is None
            assert ordinary.find(".//{*}h1").text == lines[offset]
            assert ordinary.find(".//{*}p").text == lines[offset+1]
        css = {style: archive.read(diff[0]) for style,archive in zip(STYLES,(candidate,control),strict=True)}
        marker = b"grid-template-columns: minmax(0, var(--rehearsal-cue-width)) minmax(0, 1fr);"
        assert marker in css["rehearsal"] and marker not in css["literary"]

    evidence = {"source_sha256": sha256(original).hexdigest(),
        "dramatic_script_sha256": sha256(script_path.read_bytes()).hexdigest(), "synthetic": True,
        "active_chapter": 0, "ordinary_chapters": [1,2], "exact_speech_turns": 4, "exact_stage_directions": 3,
        "same_payload_members": same, "differing_members": diff, "opf_wall_clock_delta": stamp,
        "native_structure_ok": True, "browser_verified": False, "device_verified": False,
        "publication_approved": False,
        "styles": {style: {"artifact_sha256": sha256(book.read_bytes()).hexdigest(),
                           "main_css_sha256": sha256(css[style]).hexdigest()} for style,book in books.items()}}
    (root / "structure-evidence.json").write_text(json.dumps(evidence, indent=2) + "\n", encoding="utf8")
    return books, evidence


class RehearsalBeforeTheBellTest(unittest.TestCase):
    def test_independent_stage_excerpt_preserves_roles_and_exact_source(self):
        with TemporaryDirectory() as tmp:
            _, evidence = proof(Path(tmp))
            self.assertEqual(evidence["differing_members"], ["EPUB/style/main.css"])
            self.assertTrue(evidence["synthetic"])
            self.assertFalse(evidence["publication_approved"])
