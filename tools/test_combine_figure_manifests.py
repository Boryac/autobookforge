import json
from hashlib import sha256
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from make_chapter_texture import write_texture


class AssetManifestComposeTest(unittest.TestCase):
    def test_cli_combines_pinned_inputs_for_real_epub_and_preserves_existing_manifest(self):
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

        repo = Path(__file__).resolve().parents[1]
        guide = (repo / "docs/CHAPTER-OPENER-FIGURE.md").read_text(encoding="utf8")
        fence = chr(96) * 3
        sample = guide.split(fence + "text\n", 1)[1].split("\n" + fence, 1)[0]
        with TemporaryDirectory() as temp:
            folder = Path(temp)
            source = folder / "opening.txt"
            source.write_text(sample, encoding="utf8")
            selections = (("tidal-contour", "first", sample.splitlines()[2]),
                          ("ledger-weave", "second", next(line for line in sample.splitlines() if line.startswith("\u7b2c\u4e8c\u7ae0"))))
            for index, (style, name, title) in enumerate(selections):
                write_texture(style, folder / (name + ".png"), chapter=index, chapter_title=title,
                              alt=f"Alt {index}", caption=f"Caption {index}")
            first, second = (folder / "first.json", folder / "second.json")
            output = folder / "collection.json"
            other = folder / "alternate.json"

            def combine(dest, *paths):
                return subprocess.run([sys.executable, "-B", str(repo / "tools/combine_figure_manifests.py"),
                                       str(dest), *(str(path) for path in paths)], capture_output=True)

            self.assertEqual(combine(output, first).returncode, 2)
            self.assertEqual(combine(output, first, first).returncode, 2)
            original = second.read_text(encoding="utf8")
            row = json.loads(original)
            second.write_text(json.dumps({**row, "chapter_index": 0}), encoding="utf8")
            self.assertEqual(combine(output, first, second).returncode, 2)
            second.write_text(original, encoding="utf8")
            image = folder / "second.png"
            old = image.read_bytes()
            image.write_bytes(old + b"!")
            self.assertEqual(combine(output, first, second).returncode, 2)
            self.assertFalse(output.exists())
            image.write_bytes(old)
            answer = combine(output, second, first)
            self.assertEqual(answer.returncode, 0, answer.stderr)
            self.assertFalse(json.loads(answer.stdout)["publication_approved"])
            self.assertEqual(combine(other, first, second).returncode, 0)
            frozen = output.read_bytes()
            self.assertEqual(other.read_bytes(), frozen)
            self.assertEqual(combine(output, first, second).returncode, 2)
            self.assertEqual(output.read_bytes(), frozen)
            spec = load_inline_figure(output)
            proof = AutoBookPipeline(cache_dir=str(folder / "cache")).run(
                str(source), PipelineOptions(output_dir=str(folder / "export"), inline_figure=spec, correct_level=0,
                                             use_cache=False, cover=False, font_embed="none"))
            self.assertTrue(proof.success, proof.message)
            with ZipFile(proof.output_files["epub"]) as archive:
                for index, (_, name, _) in enumerate(selections, start=1):
                    data = archive.read(f"EPUB/images/figure-{index:03d}.png")
                    self.assertEqual(sha256(data).hexdigest(), sha256((folder / (name + ".png")).read_bytes()).hexdigest())
                    self.assertIn(f'images/figure-{index:03d}.png'.encode(), archive.read(f"EPUB/chap_{index-1:04d}.xhtml"))
