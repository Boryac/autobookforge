import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.dramatic_script_manifest import load_dramatic_script
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class ScriptPipelineTest(unittest.TestCase):
    def test_exact_guide_fixture_and_rejections_in_real_pipeline(self):
        guide = Path(__file__).resolve().parents[1] / "docs" / "AUTHORED-DRAMATIC-SCRIPT.md"
        text = guide.read_text(encoding="utf-8")
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            for language, filename in (("text", "script.txt"), ("json", "script.json")):
                snippet = re.search(r"```" + language + r"\n(.*?)\n```", text, re.S).group(1)
                (root / filename).write_text(snippet, encoding="utf-8")
            manifest = root / "script.json"
            source = root / "script.txt"
            out = root / "out"
            pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))

            def run(target, **options):
                return pipeline.run(str(source), PipelineOptions(
                    output_dir=str(target), dramatic_script=load_dramatic_script(manifest),
                    cover=False, llm=False, correct_level=0, font_embed="none", use_cache=False, **options,
                ))

            result = run(out)
            self.assertTrue(result.success, result.message)
            epub = Path(result.output_files["epub"])
            frozen = epub.read_bytes()
            with ZipFile(epub) as archive:
                chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
            body = list(chapter.find(".//{*}div[@class='chapter-body']"))
            block = next(i for i, node in enumerate(body) if node.get("class") == "dramatic-script")
            self.assertEqual(body[block - 1].text, "“找票吗？”简青隔着窗问。")
            self.assertEqual([node.get("class") for node in body[block]],
                             ["script-turn", "script-stage", "script-turn"])
            self.assertEqual(body[block][1].text, "（钟响，停顿。）")
            self.assertEqual(body[block + 1].text, "卷后说明。")
            rejected = root / "rejected"
            self.assertFalse(run(rejected, formats=["epub", "mobi"]).success)
            self.assertTrue(run(rejected, dry_run=True).success)
            self.assertFalse(rejected.exists())
            data = json.loads(manifest.read_text(encoding="utf-8"))
            data["roles"][1]["text"] = "（退场。）"
            manifest.write_text(json.dumps(data), encoding="utf-8")
            self.assertFalse(run(out).success)
            self.assertEqual(epub.read_bytes(), frozen)
            manifest.write_text('{"chapter_index":0,"chapter_index":1,"roles":[]}', encoding="utf-8")
            with self.assertRaises(ValueError):
                load_dramatic_script(manifest)
