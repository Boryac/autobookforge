from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class SafeNativeOutputTests(unittest.TestCase):
    def test_failed_writer_cannot_damage_existing_epub_and_leaves_no_stage(self):
        with TemporaryDirectory() as temp:
            p = Path(temp)
            source = p / "story.txt"
            source.write_text("此前读过的书稿。", encoding="utf-8")
            output = p / "out"
            pipe = AutoBookPipeline(cache_dir=str(p / "cache"))
            opts = PipelineOptions(output_dir=str(output), title="Staged Witness", cover=False,
                                   font_embed="none", use_cache=False, llm=False, correct_level=0)
            initial = pipe.run(str(source), opts)
            path = Path(initial.output_files["epub"])
            previous = path.read_bytes()
            (output / "keep.txt").write_text("unrelated file", encoding="utf-8")
            source.write_text("这次是经过更新的书稿。", encoding="utf-8")

            def partial(_book, partial_path, **_):
                Path(partial_path).write_bytes(b"PK simulated partial EPUB data")
                raise OSError("simulated write interruption")

            with patch("autobookforge.pipeline.orchestrator.build_epub", side_effect=partial):
                with self.assertRaisesRegex(OSError, "simulated write interruption"):
                    pipe.run(str(source), opts)
            self.assertEqual(path.read_bytes(), previous)
            self.assertEqual({item.name for item in output.iterdir()}, {path.name, "keep.txt"})

            def failing_ebooklib_writer(writer):
                self.assertEqual(Path(writer.file_name).parent, output)
                self.assertNotEqual(Path(writer.file_name), path)
                Path(writer.file_name).write_bytes(b"PK second partial payload")
                raise OSError("EbookLib failed")

            with patch("ebooklib.epub.EpubWriter.write", autospec=True, side_effect=failing_ebooklib_writer):
                with self.assertRaisesRegex(OSError, "EbookLib failed"):
                    pipe.run(str(source), opts)
            self.assertEqual(path.read_bytes(), previous)
            self.assertEqual({item.name for item in output.iterdir()}, {path.name, "keep.txt"})

            after = pipe.run(str(source), opts)
            self.assertEqual(after.output_files["epub"], str(path))
            self.assertTrue(after.epub_check["ok"])
            with ZipFile(path) as zf:
                self.assertIn("这次是经过更新的书稿。".encode(), zf.read("EPUB/chap_0000.xhtml"))
            self.assertEqual({item.name for item in output.iterdir()}, {path.name, "keep.txt"})
            self.assertEqual((output / "keep.txt").read_text(encoding="utf-8"), "unrelated file")

    def test_normal_dry_run_never_creates_requested_output_folder(self):
        with TemporaryDirectory() as temp:
            p = Path(temp)
            source = p / "story.txt"
            source.write_text("此前读过的书稿。", encoding="utf-8")
            output = p / "peek" / "nested"
            pipe = AutoBookPipeline(cache_dir=str(p / "cache"))
            result = pipe.run(str(source), PipelineOptions(
                output_dir=str(output), dry_run=True, cover=False, font_embed="none",
                use_cache=False, llm=False, correct_level=0,
            ))
            self.assertTrue(result.success)
            self.assertEqual(result.output_files, {})
            self.assertFalse(output.parent.exists())
