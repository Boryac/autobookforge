from hashlib import sha256
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from PIL import Image
from make_chapter_texture import PRESETS, render_texture, write_texture


class StoneArchEngravingTest(unittest.TestCase):
    def test_exact_authored_bridge_opener_in_actual_epub(self):
        with TemporaryDirectory() as folder:
            self.verify(Path(folder))

    def verify(self, root):
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

        preset = "stone-arch-engraving"
        self.assertIn(preset, PRESETS)
        guide = (Path(__file__).resolve().parents[1] / "docs/CHAPTER-OPENER-FIGURE.md").read_text(encoding="utf8")
        fence = chr(96) * 3
        sample = guide.split(fence + "text\n", 1)[1].split("\n" + fence, 1)[0]
        chapter_title = sample.splitlines()[2]
        manuscript = root / "book.txt"
        manuscript.write_text(sample, encoding="utf8")
        png = root / "arches.png"
        alt, caption = "三孔石桥向右远去，河岸留有疏线", "石拱渡桥。AutoBookForge 程序建筑版画"
        sha = write_texture(preset, png, chapter=0, chapter_title=chapter_title, alt=alt, caption=caption)
        actual = png.read_bytes()
        self.assertEqual((actual, sha), (render_texture(preset), sha256(actual).hexdigest()))
        self.assertLess(len(actual), 160 * 1024)
        with Image.open(BytesIO(actual)) as image:
            self.assertEqual((image.size, image.mode), ((900, 420), "RGB"))
            self.assertGreater(image.convert("L").crop((20, 20, 400, 85)).getextrema()[0], 222)
            self.assertLess(image.convert("L").crop((228, 190, 700, 320)).getextrema()[0], 130)
        result = AutoBookPipeline(cache_dir=str(root / "cache")).run(str(manuscript), PipelineOptions(
            output_dir=str(root / "out"), formats=["epub"], style="openfolio", cover=False, llm=False, correct_level=0,
            font_embed="none", use_cache=False, inline_figure=load_inline_figure(png.with_suffix(".json"))))
        self.assertTrue(result.success, result.message)
        epub = Path(result.output_files["epub"])
        with ZipFile(epub) as archive:
            self.assertEqual(archive.read("EPUB/images/figure-001.png"), actual)
            chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
            opener = next(node for node in chapter.iter() if "abf-chapter-opener" in node.get("class", "").split())
            self.assertEqual([node.tag.split("}")[-1] for node in opener][:3], ["h1", "figure", "div"])
            self.assertEqual((opener[0].text, opener[1].find("{*}img").get("alt"), opener[1].findtext("{*}figcaption")),
                             (chapter_title, alt, caption))
            self.assertIsNone(ET.fromstring(archive.read("EPUB/chap_0001.xhtml")).find(".//{*}figure"))
        return epub, png
