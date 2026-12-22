import json
from io import BytesIO
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from PIL import Image

from make_chapter_texture import BACKGROUND_CREDIT, BACKGROUND_PRESETS, BACKGROUND_SIZE, render_texture, write_texture


class BackgroundTextureTest(unittest.TestCase):
    def test_actual_same_book_watermark_export_and_provenance(self):
        from autobookforge.core.chapter_watermark import load_chapter_watermark
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

        repo = Path(__file__).resolve().parents[1]
        guide = (repo / "docs/CHAPTER-OPENER-FIGURE.md").read_text(encoding="utf8")
        fence = chr(96) * 3
        sample = guide.split(fence + "text\n", 1)[1].split("\n" + fence, 1)[0]
        titles = [sample.splitlines()[2], next(x for x in sample.splitlines() if x.startswith("第二章"))]
        with TemporaryDirectory() as scratch:
            folder = Path(scratch)
            source = folder / "book.txt"
            source.write_text(sample + "\n\n第三章 归家\n\n所有记录终于齐备。", encoding="utf8")
            rows, patterns = [], []
            for index, preset in enumerate(BACKGROUND_PRESETS):
                image_path = folder / (preset + ".png")
                completed = subprocess.run([sys.executable, "-B", str(repo / "tools/make_chapter_texture.py"),
                                            preset, str(image_path)], capture_output=True, check=True)
                pins = json.loads(completed.stdout)
                self.assertEqual(pins["source"], "local-procedural-original")
                self.assertEqual(pins["credit"], BACKGROUND_CREDIT)
                blob = image_path.read_bytes()
                self.assertEqual(blob, render_texture(preset))
                self.assertLess(len(blob), 128 * 1024)
                with Image.open(BytesIO(blob)) as png:
                    self.assertEqual((png.mode, png.size), ("RGBA", BACKGROUND_SIZE))
                    alpha = png.getchannel("A")
                    self.assertEqual(alpha.crop((0, 0, 200, 360)).getextrema(), (0, 0))
                    self.assertGreater(alpha.getextrema()[1], 150)
                    patterns.append(alpha.getbbox())
                rows.append(dict(chapter_index=index, chapter_title=titles[index], png=image_path.name,
                                 sha256=pins["sha256"], credit=pins["credit"]))
                with self.assertRaises(FileExistsError):
                    write_texture(preset, image_path)
                with self.assertRaisesRegex(ValueError, "chapter-watermark"):
                    write_texture(preset, folder / "not-figure.png", chapter=index, chapter_title=titles[index],
                                  alt="Decoration", caption="Fixture")
                self.assertEqual(blob, image_path.read_bytes())
            self.assertNotEqual(patterns[0], patterns[1])
            self.assertFalse((folder / "not-figure.png").exists())

            manifest = folder / "watermarks.json"
            manifest.write_text(json.dumps({"schema": "autobookforge.chapter-watermarks.v1",
                                            "watermarks": rows[::-1]}, ensure_ascii=False), encoding="utf8")
            result = AutoBookPipeline(cache_dir=str(folder / "cache")).run(
                str(source), PipelineOptions(output_dir=str(folder / "out"), cover=False, llm=False,
                    font_embed="none", correct_level=0, use_cache=False, chapter_watermark=load_chapter_watermark(manifest)))
            self.assertTrue(result.success, result.message)
            with ZipFile(result.output_files["epub"]) as archive:
                css = archive.read("EPUB/style/main.css")
                for index, row in enumerate(rows):
                    member = f"images/chapter-watermark-{index+1:03d}.png"
                    self.assertEqual(archive.read("EPUB/" + member), (folder / row["png"]).read_bytes())
                    self.assertIn(member.encode(), css)
                    header = ET.fromstring(archive.read(f"EPUB/chap_{index:04d}.xhtml")).find(".//{*}header")
                    self.assertEqual([node.text for node in header], [titles[index], BACKGROUND_CREDIT])
                self.assertIsNone(ET.fromstring(archive.read("EPUB/chap_0002.xhtml")).find(".//{*}header"))
