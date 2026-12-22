from copy import deepcopy
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from autobookforge.llm.client import LLMClient, LLMError
from autobookforge.llm.settings import LLMSettings
from autobookforge.llm.tasks.cover_params import DEFAULT_DESIGN
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


def digest(path):
    return sha256(Path(path).read_bytes()).hexdigest()


def embedded_digest(result):
    with ZipFile(result.output_files["epub"]) as book:
        return sha256(book.read("EPUB/cover.png")).hexdigest()


class CoverReviewTests(unittest.TestCase):
    def test_model_cannot_change_actual_pipeline_cover(self):
        with TemporaryDirectory() as temp:
            p = Path(temp)
            source = p / "book.txt"
            source.write_text("第一章 海面\n\n小船泊在岸边。\n", encoding="utf-8")
            pipe = AutoBookPipeline(cache_dir=str(p / "cache"))
            cfg = dict(formats=["epub"], title="Review Witness", cover_style="folio",
                       author="Writer", correct_level=0, use_cache=False, font_embed="none")
            baseline = pipe.run(str(source), PipelineOptions(output_dir=str(p/"base"), **cfg))
            self.assertTrue(baseline.success)
            settings = LLMSettings(api_key="offline-stub", use_cache=False)
            settings.tasks = {k: k == "cover_params" for k in settings.tasks}
            suggestion = deepcopy(DEFAULT_DESIGN)
            suggestion["background"]["colors"] = ["#101020", "#902040"]
            suggestion["layout"] = "split"
            with patch.object(LLMClient, "chat_json", return_value=suggestion) as called:
                amended = pipe.run(str(source), PipelineOptions(
                    output_dir=str(p/"proposed"), llm=True, llm_settings=settings, **cfg))
            called.assert_called_once()
            self.assertTrue(amended.success)
            self.assertEqual(digest(baseline.cover_path), digest(amended.cover_path))
            self.assertEqual(embedded_digest(amended), digest(baseline.cover_path))
            self.assertEqual(amended.cover_design, {})
            self.assertEqual(amended.llm["design"], {})
            self.assertEqual(amended.llm["design_proposal"]["parameters"], suggestion)
            self.assertFalse(amended.llm["design_proposal"]["approved"])
            with patch.object(LLMClient, "chat_json", side_effect=LLMError("stub unavailable")):
                failure = pipe.run(str(source), PipelineOptions(
                    output_dir=str(p/"unavailable"), llm=True, llm_settings=settings, **cfg))
            self.assertEqual(digest(baseline.cover_path), digest(failure.cover_path))
            self.assertEqual(embedded_digest(failure), embedded_digest(baseline))
            self.assertEqual(failure.llm["design_proposal"], {})
