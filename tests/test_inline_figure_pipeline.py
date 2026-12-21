"""Exercise the local manifest and real Python production pipeline."""
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from PIL import Image

from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class FigurePipelineTest(unittest.TestCase):
    def setUp(self):
        root = TemporaryDirectory()
        self.addCleanup(root.cleanup)
        self.root = Path(root.name)
        self.text = self.root / "tide.txt"
        self.text.write_text("渡口记录\n\n第一章 渡口\n\n第一班船还没靠岸。\n\n交接完成。\n\n夜间只做记录。\n", encoding="utf-8")
        buffer = BytesIO()
        Image.new("RGB", (16, 8), (20, 80, 120)).save(buffer, format="PNG")
        self.png = buffer.getvalue()
        (self.root / "tide.png").write_bytes(self.png)
        self.manifest = self.root / "figure.json"
        self.fields = dict(chapter_index=0, after_paragraph="交接完成。", png="tide.png",
                           sha256=sha256(self.png).hexdigest(), alt="左侧台阶与右侧潮尺",
                           caption="图一　渡口潮尺")
        self.write_manifest()
        self.pipeline = AutoBookPipeline(cache_dir=str(self.root / "cache"))

    def write_manifest(self, **changes):
        self.manifest.write_text(json.dumps(self.fields | changes), encoding="utf-8")

    def run_book(self, out, *, cover=False, formats=None, dry_run=False):
        return self.pipeline.run(
            str(self.text), PipelineOptions(
                output_dir=str(out), formats=formats or ["epub"], inline_figure=load_inline_figure(self.manifest),
                style="guoxue", page_ornament="none", title_page=False, font_embed="none",
                cover=cover, correct_level=0, use_cache=False, llm=False, dry_run=dry_run,
            ),
        )

    def test_real_pipeline_packages_exact_local_plate(self):
        result = self.run_book(self.root / "export")
        self.assertTrue(result.success, result.message)
        self.assertTrue(result.epub_check["ok"])
        with ZipFile(result.output_files["epub"]) as archive:
            self.assertEqual(archive.read("EPUB/images/figure-001.png"), self.png)
            chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
        children = list(chapter.find(".//{*}div[@class='chapter-body']"))
        fig = next(i for i, node in enumerate(children) if node.tag.endswith("}figure"))
        self.assertEqual(children[fig - 1].text, self.fields["after_paragraph"])
        self.assertEqual(children[fig + 1].text, "夜间只做记录。")
        self.assertEqual(children[fig].find("{*}img").get("alt"), self.fields["alt"])
        self.assertEqual(children[fig].find("{*}figcaption").text, self.fields["caption"])

    def test_rejects_stale_anchor_and_derivatives_before_creating_output(self):
        out = self.root / "not-created"
        result = self.run_book(out, formats=["epub", "mobi"], cover=True)
        self.assertFalse(result.success)
        self.assertIn("EPUB", result.message)
        self.assertFalse(out.exists())
        self.write_manifest(after_paragraph="旧版锚点。")
        result = self.run_book(out, cover=True)
        self.assertFalse(result.success)
        self.assertIn("exact, unique", result.message)
        self.assertFalse(out.exists())

    def test_figure_dry_run_does_not_create_output(self):
        out = self.root / "dry"
        result = self.run_book(out, cover=True, dry_run=True)
        self.assertTrue(result.success, result.message)
        self.assertFalse(result.output_files)
        self.assertFalse(out.exists())

    def test_manifest_rejects_paths_duplicate_fields_bad_types_and_size(self):
        for name in ("../outside.png", "some\\tide.png", "C:tide.png", "https://host/tide.png"):
            with self.subTest(name=name):
                self.write_manifest(png=name)
                with self.assertRaises(ValueError):
                    load_inline_figure(self.manifest)
        self.write_manifest(chapter_index=False)
        with self.assertRaises(ValueError):
            load_inline_figure(self.manifest)
        self.manifest.write_text('{"png":"one.png","png":"two.png"}', encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "duplicate"):
            load_inline_figure(self.manifest)
        self.manifest.write_bytes(b" " * (16 * 1024 + 1))
        with self.assertRaisesRegex(ValueError, "too large"):
            load_inline_figure(self.manifest)
