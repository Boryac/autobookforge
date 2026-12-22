"""Run the chapter-opener guide through the actual manuscript pipeline."""

from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

from test_inline_epub_figure import png


class ChapterOpenerFigureTest(unittest.TestCase):
    def test_guide_preserves_title_figure_body_and_refuses_stale_title(self):
        guide = (Path(__file__).resolve().parents[1] / "docs/CHAPTER-OPENER-FIGURE.md").read_text(encoding="utf8")
        fence = chr(96) * 3

        def extract(kind):
            return guide.split(fence + kind + "\n", 1)[1].split("\n" + fence, 1)[0]

        with TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "opening.txt"
            source.write_text(extract("text"), encoding="utf8")
            graphic = png((900, 420))
            fields = json.loads(extract("json").replace("PNG_SHA256", sha256(graphic).hexdigest()))
            (root / fields["png"]).write_bytes(graphic)
            manifest = root / "chapter.json"

            def export(data):
                manifest.write_text(json.dumps(data), encoding="utf8")
                return AutoBookPipeline(cache_dir=str(root / "cache")).run(
                    str(source), PipelineOptions(output_dir=str(root / "out"), correct_level=0,
                                                cover=False, font_embed="none", use_cache=False,
                                                inline_figure=load_inline_figure(manifest)),
                )

            report = export(fields)
            self.assertTrue(report.success, report.message)
            epub = Path(report.output_files["epub"])
            frozen = epub.read_bytes()
            with ZipFile(epub) as archive:
                self.assertEqual(archive.read("EPUB/images/figure-001.png"), graphic)
                chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                body = list(chapter.find(".//{*}body/{*}div"))
                self.assertEqual([node.tag.rsplit("}", 1)[-1] for node in body], ["h1", "figure", "div"])
                self.assertEqual(body[0].text, fields["chapter_title"])
                self.assertEqual(body[1].find("{*}img").get("alt"), fields["alt"])
                self.assertEqual(body[1].find("{*}img").get("width"), "216")
                self.assertEqual(body[1].find("{*}figcaption").text, fields["caption"])
                self.assertEqual(len(body[2].findall("{*}p")), 2)
                other = ET.fromstring(archive.read("EPUB/chap_0001.xhtml"))
                self.assertIsNone(other.find(".//{*}figure"))
            for patch in ({"chapter_title": "Stale title"}, {"chapter_index": 9}):
                self.assertFalse(export({**fields, **patch}).success)
                self.assertEqual(epub.read_bytes(), frozen)
            for patch in ({"placement": "unknown"}, {"after_paragraph": "Unexpected"}, {"sha256": "0" * 64}):
                with self.assertRaises(ValueError):
                    export({**fields, **patch})
                self.assertEqual(epub.read_bytes(), frozen)
