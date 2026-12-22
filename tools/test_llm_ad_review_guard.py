from types import SimpleNamespace
import unittest

from autobookforge.llm.tasks import ad_filter


class Stub:
    available = True
    settings = SimpleNamespace(budget="balanced", max_tokens=1600, task_on=lambda _: True)

    def chat_json(self, *args, **kwargs):
        return {"lines": [
            {"id": idx, "action": "drop"} for idx in [0, 1, 2, 3, 4, 5, 5, -1, 99]
        ] + [{"id": "5", "action": "drop"}]}


class AdGuardTests(unittest.TestCase):
    def test_protected_and_ambiguous_lines_unchanged(self):
        lines = [
            "ISBN 9781234567890",
            "版权说明：https://example.org",
            "He said: visit https://example.org",
            "「www.example.org」",
            "普通标题",
            "TOKEN-ID 39",
            "更多精彩小说请访问 www.999.com",
            "QQ群：123456789 欢迎加入交流",
        ]
        source = "\n".join(lines) + "\n"
        result, clean = ad_filter.filter_text(Stub(), source)
        self.assertEqual(clean, "\n".join(lines[:6]) + "\n")
        self.assertEqual(result.data["llm_review_line_numbers"], [6])
        self.assertEqual(result.data["llm_dropped"], 0)
        self.assertEqual(result.data["rule_dropped"], 2)
        self.assertEqual(result.applied, 0)
        self.assertEqual(ad_filter.suspicious_lines(source), [(5, lines[5])])
        self.assertEqual(ad_filter.preview(source)["rule_dropped"], 2)

    def test_legal_sources_and_dialogue_are_not_dispatched(self):
        source = "\n".join([
            "CC BY 4.0 https://example.org",
            "来源：https://example.org",
            "All rights reserved. www.example.org",
            "她说：https://example.org",
            "[Archive](https://example.org)",
        ])
        result, clean = ad_filter.filter_text(Stub(), source)
        self.assertEqual(clean, source)
        self.assertEqual(result.items_sent, 0)

    def test_previous_batch_and_protected_context_cannot_be_used(self):
        class CrossBatch(Stub):
            def __init__(self):
                self.prompts = []

            def chat_json(self, _task, prompt, **kwargs):
                self.prompts.append(prompt)
                ids = [41] if len(self.prompts) == 1 else [1]
                return {"lines": [{"id": idx, "action": "drop"} for idx in ids]}

        stub = CrossBatch()
        source = "\n".join(["ISBN PRIVATE-123"] + [f"TOKEN-ID {i}" for i in range(82)])
        result, clean = ad_filter.filter_text(stub, source)
        self.assertEqual(clean, source)
        self.assertGreater(len(stub.prompts), 1)
        self.assertNotIn("PRIVATE-123", "".join(stub.prompts))
        self.assertEqual(result.data["llm_review_line_numbers"], [])
