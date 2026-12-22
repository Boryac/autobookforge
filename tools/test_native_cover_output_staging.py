import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class NativeCoverOutputTests(unittest.TestCase):
    def test_real_cover_does_not_replace_previous_sidecar_on_epub_failure(self):
        with TemporaryDirectory() as temp:
            p = Path(temp)
            source, out = p / "book.txt", p / "output"
            source.write_text("本次为真实的封面生成测试。", encoding="utf-8")
            pipe = AutoBookPipeline(cache_dir=str(p / "cache"))
            common = dict(output_dir=str(out), title="Cover Witness", author="Fixture Author",
                          cover=True, font_embed="none", use_cache=False, llm=False, correct_level=0)
            baseline = pipe.run(str(source), PipelineOptions(cover_style="folio", **common))
            self.assertTrue(baseline.success, baseline.message)
            png = Path(baseline.cover_path)
            epub = Path(baseline.output_files["epub"])
            old_cover, old_book = png.read_bytes(), epub.read_bytes()
            (out / "untouched.txt").write_bytes(b"keep")
            original_paths = {png.name, epub.name, "untouched.txt"}

            with patch("ebooklib.epub.EpubWriter.write", side_effect=OSError("fixture writer interrupted")):
                with self.assertRaisesRegex(OSError, "fixture writer interrupted"):
                    pipe.run(str(source), PipelineOptions(cover_style="plate", **common))
            self.assertEqual(png.read_bytes(), old_cover)
            self.assertEqual(epub.read_bytes(), old_book)
            self.assertEqual({f.name for f in out.iterdir()}, original_paths)

            renewed = pipe.run(str(source), PipelineOptions(cover_style="plate", **common))
            self.assertEqual(renewed.cover_path, str(png))
            self.assertEqual(renewed.output_files["epub"], str(epub))
            self.assertNotEqual(png.read_bytes(), old_cover)
            with ZipFile(epub) as archive:
                self.assertEqual(archive.read("EPUB/cover.png"), png.read_bytes())
            self.assertEqual({f.name for f in out.iterdir()}, original_paths)
            self.assertEqual((out / "untouched.txt").read_bytes(), b"keep")

    def test_partial_cover_render_does_not_damage_prior_sidecar(self):
        with TemporaryDirectory() as temp:
            p = Path(temp)
            source, out = p / "book.txt", p / "output"
            source.write_text("正文在这里。", encoding="utf-8")
            pipe = AutoBookPipeline(cache_dir=str(p / "cache"))
            options = PipelineOptions(output_dir=str(out), title="Cover Witness", cover=True,
                                      cover_style="folio", font_embed="none", use_cache=False, correct_level=0)
            baseline = pipe.run(str(source), options)
            png = Path(baseline.cover_path)
            old = png.read_bytes()

            def interrupted(_title, _author, path, **_opts):
                Path(path).write_bytes(b"partial png bytes")
                raise OSError("render interrupted")

            with patch("autobookforge.pipeline.orchestrator.generate_cover", side_effect=interrupted):
                result = pipe.run(str(source), options)
            self.assertTrue(result.success)
            self.assertEqual(result.cover_path, "")
            self.assertEqual(png.read_bytes(), old)
            with ZipFile(result.output_files["epub"]) as archive:
                self.assertNotIn("EPUB/cover.png", archive.namelist())
            self.assertEqual(sorted(f.name for f in out.iterdir()), ["Cover Witness.epub", "Cover Witness_cover.png"])

    def test_sidecar_publish_failure_does_not_claim_an_older_cover(self):
        with TemporaryDirectory() as temp:
            p = Path(temp)
            source, out = p / "book.txt", p / "output"
            source.write_text("封面写入证明。", encoding="utf-8")
            pipe = AutoBookPipeline(cache_dir=str(p / "cache"))
            common = dict(output_dir=str(out), title="Cover Witness", cover=True,
                          font_embed="none", use_cache=False, correct_level=0)
            baseline = pipe.run(str(source), PipelineOptions(cover_style="folio", **common))
            png = Path(baseline.cover_path)
            previous = png.read_bytes()
            real_replace = os.replace

            def locked(stage, destination):
                if Path(destination) == png:
                    raise PermissionError("sidecar locked")
                return real_replace(stage, destination)

            with patch("autobookforge.pipeline.orchestrator.os.replace", side_effect=locked):
                result = pipe.run(str(source), PipelineOptions(cover_style="plate", **common))
            self.assertTrue(result.success)
            self.assertEqual(result.cover_path, "")
            self.assertEqual(png.read_bytes(), previous)
            with ZipFile(result.output_files["epub"]) as archive:
                self.assertNotEqual(archive.read("EPUB/cover.png"), previous)
            self.assertEqual(sorted(f.name for f in out.iterdir()), ["Cover Witness.epub", "Cover Witness_cover.png"])
