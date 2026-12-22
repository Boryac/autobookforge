from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from make_chapter_texture import render_texture, write_texture


class EngravingOpenerTest(unittest.TestCase):
    def test_actual_epub_pins_original_engraving_and_keeps_live_text(self):
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

        preset = "botanical-engraving"
        guide = (Path(__file__).resolve().parents[1] / "docs/CHAPTER-OPENER-FIGURE.md").read_text(encoding="utf8")
        fence = chr(96) * 3
        sample = guide.split(fence + "text\n", 1)[1].split("\n" + fence, 1)[0]
        title = sample.splitlines()[2]
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            source = d / "opening.txt"
            source.write_text(sample, encoding="utf8")
            png = d / "engraving.png"
            caption = "章首纹样。AutoBookForge 程序植物版画"
            options = dict(chapter=0, chapter_title=title, alt="带有细纹的抽象枝叶版画", caption=caption)
            digest = write_texture(preset, png, **options)
            data = png.read_bytes()
            self.assertEqual((sha256(data).hexdigest(), data), (digest, render_texture(preset)))
            self.assertLess(len(data), 160 * 1024)
            with self.assertRaises(FileExistsError):
                write_texture(preset, png, **options)
            result = AutoBookPipeline(cache_dir=str(d / "cache")).run(str(source), PipelineOptions(
                output_dir=str(d / "out"), correct_level=0, llm=False, cover=False, use_cache=False, font_embed="none",
                inline_figure=load_inline_figure(png.with_suffix(".json"))))
            self.assertTrue(result.success, result.message)
            with ZipFile(result.output_files["epub"]) as archive:
                self.assertEqual(archive.read("EPUB/images/figure-001.png"), data)
                root = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                opener = root.find(".//{*}div[@class='epub-page abf-chapter-opener']")
                if opener is None:
                    opener = next(node for node in root.iter() if "abf-chapter-opener" in node.get("class", "").split())
                self.assertEqual([node.tag.split("}")[-1] for node in opener][:3], ["h1", "figure", "div"])
                self.assertEqual(opener[0].text, title)
                self.assertEqual(opener[1].find("{*}img").get("alt"), options["alt"])
                self.assertEqual(opener[1].find("{*}figcaption").text, caption)
                self.assertEqual(opener[2].get("class"), "chapter-body")
