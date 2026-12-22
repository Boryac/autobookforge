from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.core.illustrated_lesson import load_illustrated_lesson
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from test_inline_epub_figure import png


class ReadAlongLayoutTest(unittest.TestCase):
    def test_full_picture_and_two_native_zones_keep_literal_reading_order(self):
        self.assertEqual(normalize_style("共读"), "readalong")
        self.assertIn({"id": "readalong", "label": "共读（候选）", "file": "readalong.css"}, style_choices())
        guide = Path("docs/ILLUSTRATED-READING-LESSON.md").read_text(encoding="utf-8")
        fence = chr(96) * 3

        def sample(kind):
            return guide.split(fence + kind + "\n", 1)[1].split("\n" + fence, 1)[0]

        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source = root / "reading.txt"
            source.write_text(sample("text"), encoding="utf-8")
            picture = png((900, 420))
            data = json.loads(sample("json").replace("PNG_SHA256", sha256(picture).hexdigest()))
            (root / data["png"]).write_bytes(picture)
            manifest = root / "lesson.json"
            manifest.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
            lesson = load_illustrated_lesson(manifest)
            pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))
            outputs = []
            for style in ("共读", "literary"):
                result = pipeline.run(str(source), PipelineOptions(
                    output_dir=str(root / style), style=style, cover=False, llm=False,
                    correct_level=0, font_embed="none", use_cache=False, illustrated_lesson=lesson,
                ))
                self.assertTrue(result.success, result.message)
                self.assertTrue(result.epub_check["ok"])
                outputs.append(result.output_files["epub"])
            with ZipFile(outputs[0]) as readalong, ZipFile(outputs[1]) as reference:
                self.assertEqual(readalong.namelist(), reference.namelist())
                for entry in readalong.namelist():
                    if entry.endswith(".xhtml"):
                        self.assertEqual(readalong.read(entry), reference.read(entry))
                image_entry = "EPUB/images/illustrated-lesson.png"
                self.assertEqual(readalong.read(image_entry), picture)
                self.assertEqual(reference.read(image_entry), picture)
                doc = ET.fromstring(readalong.read("EPUB/chap_0000.xhtml"))
                head = doc.find("{*}head")
                for link in head.findall("{*}link[@rel='stylesheet']"):
                    head.remove(link)
                fig, zones = list(doc.find(".//*[@class='abf-illustrated-lesson']"))
                self.assertEqual(fig.find("{*}img").get("alt"), data["alt"])
                self.assertEqual(fig.find("{*}figcaption").text, data["caption"])
                self.assertEqual([el.find("{*}h2").text for el in zones], ["一起读", "给家长"])
                self.assertEqual([el.find("{*}p").text for el in zones], [data["child"], data["parent"]])
                css = readalong.read("EPUB/style/main.css")
                for marker in (b"div.abf-illustrated-lesson { display: block;",
                               b"width: 100%;", b"height: auto;",
                               b"@media screen and (min-width: 48em)",
                               b"grid-template-columns: minmax(0, 2fr) minmax(0, 1fr);"):
                    self.assertIn(marker, css)
                self.assertNotIn(b"div.abf-illustrated-lesson { display: block;",
                                 reference.read("EPUB/style/main.css"))
