import json
from hashlib import sha256
from io import BytesIO
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from PIL import Image

from make_chapter_texture import BACKGROUND_PRESETS, render_texture


class DuskHeadingAccentTest(unittest.TestCase):
    def test_single_selected_chapter_pins_transparent_motif_and_keeps_live_text(self):
        from autobookforge.core.chapter_watermark import load_chapter_watermark
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

        preset = "dusk-flight"
        self.assertIn(preset, BACKGROUND_PRESETS)
        repo = Path(__file__).resolve().parents[1]
        guide = (repo / "docs/CHAPTER-OPENER-FIGURE.md").read_text(encoding="utf8")
        fence = chr(96) * 3
        sample = guide.split(fence + "text\n", 1)[1].split("\n" + fence, 1)[0]
        chapter = next(line for line in sample.splitlines() if line.startswith("第二章"))
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            source = d / "book.txt"
            source.write_text(sample, encoding="utf8")
            png = d / "dusk.png"
            p = subprocess.run([sys.executable, "-B", str(repo / "tools/make_chapter_texture.py"),
                                preset, str(png)], capture_output=True, check=True)
            provenance = json.loads(p.stdout)
            self.assertEqual(provenance["source"], "local-procedural-original")
            data = png.read_bytes()
            self.assertEqual((provenance["sha256"], data), (sha256(data).hexdigest(), render_texture(preset)))
            self.assertLess(len(data), 80 * 1024)
            with Image.open(BytesIO(data)) as image:
                self.assertEqual((image.mode, image.size), ("RGBA", (720, 360)))
                with image.getchannel("A") as alpha:
                    self.assertEqual(alpha.crop((0, 0, 230, 360)).getextrema(), (0, 0))
                    self.assertGreaterEqual(alpha.getextrema()[1], 200)
            manifest = d / "watermark.json"
            manifest.write_text(json.dumps(dict(chapter_index=1, chapter_title=chapter, png=png.name,
                sha256=provenance["sha256"], credit=provenance["credit"]), ensure_ascii=False), encoding="utf8")
            result = AutoBookPipeline(cache_dir=str(d / "cache")).run(str(source), PipelineOptions(
                output_dir=str(d / "out"), cover=False, llm=False, correct_level=0, font_embed="none",
                use_cache=False, chapter_watermark=load_chapter_watermark(manifest)))
            self.assertTrue(result.success, result.message)
            with ZipFile(result.output_files["epub"]) as archive:
                member = "images/chapter-watermark-001.png"
                self.assertEqual(archive.read("EPUB/" + member), data)
                self.assertIn(member.encode(), archive.read("EPUB/style/main.css"))
                first = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                self.assertIsNone(first.find(".//{*}header"))
                second = ET.fromstring(archive.read("EPUB/chap_0001.xhtml"))
                header = second.find(".//{*}header")
                self.assertEqual([node.text for node in header], [chapter, provenance["credit"]])
