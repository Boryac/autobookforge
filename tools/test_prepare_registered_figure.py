import hashlib
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from make_chapter_texture import render_texture


class RegistryFigureTest(unittest.TestCase):
    def test_cli_selects_exact_author_record_and_exports_actual_epub(self):
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

        repo = Path(__file__).resolve().parents[1]
        guide = (repo / "docs/CHAPTER-OPENER-FIGURE.md").read_text(encoding="utf8")
        fence = chr(96) * 3
        content = guide.split(fence + "text\n", 1)[1].split("\n" + fence, 1)[0]
        chapter_title = content.splitlines()[2]
        with TemporaryDirectory() as temp:
            folder = Path(temp)
            source = folder / "opening.txt"
            source.write_text(content, encoding="utf8")
            png, evidence = render_texture("tidal-contour"), b"Human exercise review fixture only."
            png_path, evidence_path = folder / "art.png", folder / "proof.txt"
            png_path.write_bytes(png)
            evidence_path.write_bytes(evidence)
            entry = dict(png=png_path.name, png_sha256=hashlib.sha256(png).hexdigest(),
                         evidence=evidence_path.name, evidence_sha256=hashlib.sha256(evidence).hexdigest(),
                         source_label="Synthetic project asset", credit="Credit supplied by author",
                         human_use_scope="local proof only")
            text = json.dumps({"schema": "autobookforge.local-assets.v1", "assets": {"sample": entry}})
            registry = folder / "registry.json"
            registry.write_text(text, encoding="utf8")
            output = folder / "selected.json"

            def cli(scope="local proof only", name=output.name):
                return subprocess.run(
                    [sys.executable, "-B", str(repo / "tools/prepare_registered_figure.py"), str(registry),
                     "sample", "--use", scope, "--chapter", "0", "--chapter-title", chapter_title,
                     "--alt", "Tidal curves", "--caption", "Opening texture", "--output", name],
                    capture_output=True)

            self.assertEqual(cli("commercial release").returncode, 2)
            for path, original in ((evidence_path, evidence), (png_path, png)):
                path.write_bytes(original + b"!")
                self.assertEqual(cli().returncode, 2)
                self.assertFalse(output.exists())
                path.write_bytes(original)
            registry.write_text(text.replace('"sample":', '"sample":{},"sample":'), encoding="utf8")
            self.assertEqual(cli().returncode, 2)
            self.assertFalse(output.exists())
            registry.write_text(text, encoding="utf8")
            self.assertEqual(cli(name="../outside.json").returncode, 2)
            selected = cli()
            self.assertEqual(selected.returncode, 0, selected.stderr)
            self.assertFalse(json.loads(selected.stdout)["publication_approved"])
            frozen = output.read_bytes()
            self.assertEqual(cli().returncode, 2)
            self.assertEqual(output.read_bytes(), frozen)
            spec = load_inline_figure(output)
            self.assertEqual(spec.caption, "Opening texture | Credit supplied by author")
            result = AutoBookPipeline(cache_dir=str(folder / "cache")).run(
                str(source), PipelineOptions(output_dir=str(folder / "out"), inline_figure=spec, correct_level=0,
                                             use_cache=False, font_embed="none", cover=False))
            self.assertTrue(result.success, result.message)
            with ZipFile(result.output_files["epub"]) as archive:
                self.assertEqual(archive.read("EPUB/images/figure-001.png"), png)
                chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                caption = chapter.find(".//{*}body/{*}div/{*}figure/{*}figcaption")
                self.assertEqual(caption.text, spec.caption)
