from types import SimpleNamespace
import unittest

from autobookforge.llm.schema import SCHEMA_FIXES, validate
from autobookforge.llm.tasks.proofread import _plan_replacements, proofread_chapters


class LocalReply:
    available = True
    settings = SimpleNamespace(budget="economy", max_tokens=500, task_on=lambda name: True)

    def __init__(self, reply):
        self.reply = reply
        self.calls = 0

    def iter_parallel(self, function, groups):
        for group in groups:
            yield function(group)

    def chat_json(self, *_args, **_kwargs):
        self.calls += 1
        return self.reply


class LlmProofreadGuard(unittest.TestCase):
    def test_model_reply_cannot_insert_structure_but_keeps_exact_repeated_typo_fixes(self):
        unsafe = {"original": "危笑", "replacement": "微笑\n\n新增一段"}
        regular = {"original": "危笑", "replacement": "微笑", "type": "错别字"}
        reply = {"blocks": [{"id": 0, "fixes": [unsafe, regular]}]}
        self.assertEqual(validate(reply, SCHEMA_FIXES), [])  # schema alone doesn't enforce literal safety
        client = LocalReply(reply)
        chapter = SimpleNamespace(content="她露出危笑。两个人看到对方都露出危笑。")
        result, outcome = proofread_chapters(client, [chapter], min_chars=1)
        self.assertEqual(client.calls, 1)
        self.assertEqual(result.applied, 0)
        self.assertEqual(chapter.content, "她露出危笑。两个人看到对方都露出危笑。")
        self.assertEqual(outcome.corrections_by_chapter, {})
        suggestions = result.data["proofread_suggestions_by_chapter"][0]
        self.assertEqual([c["replacement"] for c in suggestions], ["微笑", "微笑"])
        self.assertEqual([chapter.content[c["start"]:c["end"]] for c in suggestions], ["危笑", "危笑"])

    def test_overflow_blank_nonliteral_and_hidden_control_patches_are_not_planned(self):
        for bad in ("\r", "\t", "\u0085", "\u2028", "\u2029", "\u202e", "\u200b", "\x00", "\ud800",
                    "", "　 ", None, 42, "字" * 41):
            with self.subTest(bad=repr(bad)):
                self.assertEqual(_plan_replacements("危笑而过。",
                                                   [{"original": "危笑", "replacement": bad}]), [])
        self.assertEqual(_plan_replacements("危\n笑", [{"original": "危\n笑", "replacement": "微笑"}]), [])
        self.assertEqual(_plan_replacements("危笑", [None, "bad", {"original": "危笑", "replacement": "微笑",
                                                                  "type": "bad\nline"}]),
                         [(0, "危笑", "微笑", "校对")])

    def test_visible_chinese_punctuation_and_non_ascii_conventions_remain_exact(self):
        source = "“危笑”与“危笑”。"
        fixes = [{"original": "危笑", "replacement": "微笑"}, {"original": "。", "replacement": "！"}]
        planned = _plan_replacements(source, fixes)
        self.assertEqual([source[pos:pos + len(orig)] for pos, orig, _, _ in planned], ["危笑", "危笑", "。"])
        self.assertEqual([repl for _, _, repl, _ in planned], ["微笑", "微笑", "！"])

    def test_duplicate_cross_batch_and_boolean_ids_never_make_proposals(self):
        regular = {"original": "危笑", "replacement": "微笑"}
        class ChangingReply(LocalReply):
            def chat_json(self, *_args, **_kwargs):
                self.calls += 1
                ids = [0, 0, 1, False] if self.calls == 1 else [0, True]
                return {"blocks": [{"id": idx, "fixes": [regular]} for idx in ids]}

        client = ChangingReply(None)
        chapters = [SimpleNamespace(content="她露出危笑。") for _ in range(2)]
        res, outcome = proofread_chapters(client, chapters, min_chars=1,
                                            tier=SimpleNamespace(batch_size=1, chunk_size=100))
        self.assertEqual(client.calls, 2)
        self.assertEqual(res.data.get("proofread_suggestions_by_chapter", {}), {})
        self.assertEqual(outcome.corrections_by_chapter, {})
