from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile
from types import SimpleNamespace as NS
import unittest
from unittest.mock import patch

from autobookforge.llm.client import LLMClient
from autobookforge.llm.settings import LLMSettings
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from autobookforge.llm.tasks.toc import fix_toc


class Stub:
    available = True
    settings = NS(budget="standard", max_tokens=1600, task_on=lambda _: True)

    def __init__(self, groups):
        self.groups = iter(groups)

    def chat_json(self, *_args, **_kwargs):
        return {"toc": [
            {"index": i, "title": title, "level": level, "parent": parent}
            for i, title, level, parent in next(self.groups)
        ]}


class TocReviewTests(unittest.TestCase):
    def test_actual_export_inputs_stay_unchanged_with_offline_model(self):
        original = [("卷一", 1), ("海湾", 2), ("灯塔", 2), ("脚注", 3), ("附录", 2), ("结语", 2)]
        chapters = [NS(index=0, title=t, level=level, content="正文。") for t, level in original]
        client = Stub([
            [(1, "海湾勘误", 3, 0), (3, "抢占下一批", 2, None), (2, "重复一", 3, None),
             (2, "重复二", 2, None), (True, "布尔索引", 2, None)],
            [(0, "改前批", 3, None), (3, "变更\n层级", 2, None), (4, "附录次序", 2, 5),
             (5, "结语候选", 2, None)],
        ])
        with patch("autobookforge.llm.tasks.toc.get_tier", return_value=NS(batch_size=3)):
            result = fix_toc(client, chapters, limit=6)
        self.assertEqual([(c.title, c.level) for c in chapters], original)
        self.assertEqual(result.applied, 0)
        self.assertTrue(result.ok)
        self.assertEqual(result.data["toc_suggestions"], [
            {"chapter_position": 2, "original_title": "海湾", "original_level": 2,
             "proposed_title": "海湾勘误", "proposed_level": 3, "proposed_parent_position": 1},
            {"chapter_position": 6, "original_title": "结语", "original_level": 2,
             "proposed_title": "结语候选", "proposed_level": 2, "proposed_parent_position": None},
        ])

    def test_actual_epub_navigation_uses_original_hierarchy(self):
        with TemporaryDirectory() as temp:
            p = Path(temp)
            source = p / "book.txt"
            source.write_text(
                "第一章 海湾\n\n" + "小船在岸边。"*150 + "\n\n第二章 灯塔\n\n" +
                "夜里升灯。"*150 + "\n", encoding="utf-8",
            )
            pipe = AutoBookPipeline(cache_dir=str(p / "cache"))
            cfg = dict(formats=["epub"], title="Review Witness", cover=False,
                       correct_level=0, use_cache=False, font_embed="none")
            baseline = pipe.run(str(source), PipelineOptions(output_dir=str(p / "base"), **cfg))
            settings = LLMSettings(api_key="offline-stub", use_cache=False)
            settings.tasks = {k: k == "toc" for k in settings.tasks}
            response = {"toc": [{"index": 0, "title": "改写海湾", "level": 1},
                                {"index": 1, "title": "改写灯塔", "level": 3, "parent": 0}]}
            with patch.object(LLMClient, "chat_json", return_value=response) as called:
                amended = pipe.run(str(source), PipelineOptions(
                    output_dir=str(p / "proposed"), llm=True, llm_settings=settings, **cfg))
            called.assert_called_once()
            for result in (baseline, amended):
                self.assertTrue(result.success)
                self.assertEqual(result.chapter_count, 2)
            with ZipFile(baseline.output_files["epub"]) as left, ZipFile(amended.output_files["epub"]) as right:
                self.assertEqual(left.read("EPUB/nav.xhtml"), right.read("EPUB/nav.xhtml"))
                self.assertEqual(left.read("EPUB/toc.ncx"), right.read("EPUB/toc.ncx"))
            advisory = pipe.runner.results["toc"].data["toc_suggestions"]
            self.assertEqual(advisory[1]["proposed_title"], "改写灯塔")
