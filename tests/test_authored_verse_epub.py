import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.verse_manifest import load_authored_verse
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AuthoredVerseEpubTest(unittest.TestCase):
    def test_exact_guide_stanzas_round_trip_and_stale_never_overwrites(self):
        guide = Path(__file__).resolve().parents[1] / "docs" / "AUTHORED-VERSE.md"
        text = guide.read_text(encoding="utf-8")
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            for lang, name in (("text", "verse.txt"), ("json", "verse.json")):
                snippet = re.search(chr(96)*3 + lang + r"\n(.*?)\n"+chr(96)*3, text, re.S).group(1)
                (root / name).write_text(snippet, encoding="utf-8")
            source = root / "verse.txt"
            manifest = root / "verse.json"
            data = json.loads(manifest.read_text(encoding="utf-8"))
            pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))

            def run(out, **kw):
                return pipeline.run(str(source), PipelineOptions(
                    output_dir=str(out), authored_verse=load_authored_verse(manifest),
                    cover=False, llm=False, correct_level=0, font_embed="none", use_cache=False, **kw,
                ))
            out = root / "out"
            good = run(out)
            self.assertTrue(good.success, good.message)
            epub = Path(good.output_files["epub"])
            frozen = epub.read_bytes()
            with ZipFile(epub) as archive:
                chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                css = archive.read("EPUB/style/main.css").decode()
            body = list(chapter.find(".//{*}div[@class='chapter-body']"))
            i = next(i for i, node in enumerate(body) if node.get("class") == "authored-verse")
            self.assertEqual(body[i-1].text, "桥栏留了一夜的霜。")
            self.assertEqual(body[i+1].text, "这些句子是虚构样稿。")
            self.assertEqual([[elem.text for elem in stanza.findall("{*}span")] for stanza in body[i]], data["stanzas"])
            self.assertEqual([len(stanza.findall("{*}br")) for stanza in body[i]], [1, 1])
            self.assertIn("text-indent: -1em", css)
            self.assertFalse(run(root / "rejected", formats=["epub", "mobi"]).success)
            self.assertTrue(run(root / "rejected", dry_run=True).success)
            self.assertFalse((root / "rejected").exists())
            data["stanzas"][0][0] = "过期诗行"
            manifest.write_text(json.dumps(data), encoding="utf-8")
            self.assertFalse(run(out).success)
            self.assertEqual(epub.read_bytes(), frozen)
            for invalid in ('{"chapter_index":0,"chapter_index":1,"stanzas":[["a","b"]]}',
                            '{"chapter_index":0,"stanzas":[[]]}', " " * 16385):
                manifest.write_text(invalid, encoding="utf-8")
                with self.assertRaises(ValueError):
                    load_authored_verse(manifest)
