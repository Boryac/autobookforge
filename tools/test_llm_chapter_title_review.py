from types import SimpleNamespace as NS
import unittest

from autobookforge.llm.tasks.chapter_titles import generate_titles


def chapters(titles):
    return [NS(index=99, title=t, content="篇章正文。" * 80) for t in titles]


class Stub:
    available = True
    settings = NS(budget="balanced", max_tokens=1600, task_on=lambda _: True)

    def __init__(self, *responses):
        self.responses = iter(responses)

    def chat_json(self, *_args, **_kwargs):
        return {"titles": [{"index": i, "title": t} for i, t in next(self.responses)]}


class TitleReviewTests(unittest.TestCase):
    def test_only_safe_unique_current_batch_is_suggested(self):
        src = chapters(["第1章", "尾声", "第3章", "第4章", "第5章", "第6章", "第7章", ""])
        src[-1].content = "短"
        model = Stub(
            [(0, "雾中远帆"), (1, "不要替换"), (2, "换行\n注入"), (3, "建议一"),
             (3, "建议二"), (4, "含\u202e控制"), (5, "x" * 35), (6, "抢占下一批")],
            [(6, "晨光"), (0, "改前批"), (True, "布尔"), ("6", "字符串")],
        )
        result = generate_titles(model, src, book_title="测试", tier=NS(batch_size=5))
        self.assertEqual([c.title for c in src], ["第1章", "尾声", "第3章", "第4章", "第5章", "第6章", "第7章", "第8章"])
        self.assertEqual(result.applied, 1)
        self.assertEqual(result.data["title_suggestions"], [
            {"chapter_position": 1, "original_title": "第1章", "proposed_title": "第1章 雾中远帆"},
            {"chapter_position": 7, "original_title": "第7章", "proposed_title": "第7章 晨光"},
        ])

    def test_long_blank_stays_blank_pending_review(self):
        src = chapters(["", "作者标题"])
        result = generate_titles(Stub([(0, "桥边"), (1, "越权")]), src, book_title="测试")
        self.assertEqual([c.title for c in src], ["", "作者标题"])
        self.assertEqual(result.applied, 0)
        self.assertTrue(result.ok)
        self.assertEqual(result.data["title_suggestions"][0]["proposed_title"], "第1章 桥边")
