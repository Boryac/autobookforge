from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from autobookforge.llm.client import LLMClient
from autobookforge.llm.settings import LLMSettings
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class ProofreadReviewTests(unittest.TestCase):
    def test_actual_export_ignores_unapproved_literal_fixes(self):
        with TemporaryDirectory() as temp:
            p = Path(temp)
            source = p / "book.txt"
            original = ("第一章 海湾\n\n这座雾琢小镇靠海。" + "船停在岸边。" * 40 + "\n").encode()
            source.write_bytes(original)
            pipe = AutoBookPipeline(cache_dir=str(p / "cache"))
            cfg = dict(cover=False, title="Review Witness", author="Writer", use_cache=False,
                       font_embed="none", correct_level=0)
            base = pipe.run(str(source), PipelineOptions(output_dir=str(p / "base"), **cfg))
            settings = LLMSettings(api_key="offline-stub", use_cache=False)
            settings.tasks = {k: k == "proofread" for k in settings.tasks}
            reply = {"blocks": [{"id": 0, "fixes": [{"original": "雾琢", "replacement": "雾港"}]}]}
            with patch.object(LLMClient, "chat_json", return_value=reply) as called:
                reviewed = pipe.run(str(source), PipelineOptions(
                    output_dir=str(p / "reviewed"), llm=True, llm_settings=settings, **cfg))
            called.assert_called_once()
            self.assertTrue(base.success and reviewed.success)
            with ZipFile(base.output_files["epub"]) as left, ZipFile(reviewed.output_files["epub"]) as right:
                titles = [name for name in left.namelist() if name.startswith("EPUB/") and name.endswith(".xhtml")]
                self.assertTrue(any("雾琢".encode() in left.read(name) for name in titles))
                for name in titles:
                    self.assertEqual(left.read(name), right.read(name))
            self.assertEqual(source.read_bytes(), original)
            result = pipe.runner.results["proofread"]
            self.assertEqual(result.applied, 0)
            self.assertEqual(result.data["proofread_suggestions_by_chapter"][0][0]["replacement"], "雾港")
            self.assertNotIn("雾港", str(reviewed.llm))
