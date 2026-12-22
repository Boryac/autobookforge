from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from PIL import Image

from make_chapter_texture import PRESETS, render_texture, write_texture


class LandscapeOpenerTest(unittest.TestCase):
    def test_pins_landscape_and_live_opener_in_actual_epub(self):
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

        preset = "river-mist-landscape"
        self.assertIn(preset, PRESETS)
        guide = (Path(__file__).resolve().parents[1] / "docs/CHAPTER-OPENER-FIGURE.md").read_text(encoding="utf8")
        fence = chr(96) * 3
        sample = guide.split(fence + "text\n", 1)[1].split("\n" + fence, 1)[0]
        title = sample.splitlines()[2]
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            source = d / "opening.txt"
            source.write_text(sample, encoding="utf8")
            png = d / "mist.png"
            caption = "河岸烟岚。AutoBookForge 程序山水"
            alt = "疏松立在近岸，浅河穿过远山"
            digest = write_texture(preset, png, chapter=0, chapter_title=title, alt=alt, caption=caption)
            image = png.read_bytes()
            self.assertEqual(render_texture(preset), image)
            self.assertLess(len(image), 256 * 1024)
            with Image.open(BytesIO(image)) as proof:
                self.assertEqual((proof.mode, proof.size), ("RGB", (900, 420)))
                self.assertLess(proof.crop((25, 25, 240, 85)).convert("L").getextrema()[0], 242)
                self.assertGreater(proof.crop((25, 25, 240, 85)).convert("L").getextrema()[0], 224)
                self.assertLess(proof.crop((700, 215, 850, 350)).convert("L").getextrema()[0], 125)
            selection = load_inline_figure(png.with_suffix(".json"))
            self.assertEqual(selection.sha256, digest)
            result = AutoBookPipeline(cache_dir=str(d / "cache")).run(str(source), PipelineOptions(
                output_dir=str(d / "out"), correct_level=0, llm=False, cover=False, use_cache=False, font_embed="none",
                inline_figure=selection))
            self.assertTrue(result.success, result.message)
            with ZipFile(result.output_files["epub"]) as archive:
                self.assertEqual(archive.read("EPUB/images/figure-001.png"), image)
                root = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                opener = next(node for node in root.iter() if "abf-chapter-opener" in node.get("class", "").split())
                self.assertEqual([node.tag.split("}")[-1] for node in opener][:3], ["h1", "figure", "div"])
                self.assertEqual(opener[0].text, title)
                self.assertEqual(opener[1].find("{*}img").get("alt"), alt)
                self.assertEqual(opener[1].find("{*}figcaption").text, caption)
