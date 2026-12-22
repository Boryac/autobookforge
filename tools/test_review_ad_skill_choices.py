import unittest
from review_ad_skill_choices import inspect, select, encode

class AdSkillChoiceTest(unittest.TestCase):
    def test_exact_review_only_and_legal_notice_exclusion(self):
        raw=("ISBN 9781234567890\r\n版权说明：https://example.org\r\n"
             "TOKEN-ID 39\r\n更多精彩小说请访问 www.999.com\r\n"
             "第三行？原文仍保持不变。").encode()
        report=inspect(raw)
        self.assertEqual([r["id"] for r in report["candidates"]],["line-3"])
        self.assertEqual(report["rule_marked_count"],1)
        picked=select(raw,encode(report),b'{"candidate_id":"line-3"}')
        self.assertEqual(picked["selected_line"],3)
        self.assertFalse(picked["source_edited"])
        self.assertFalse(picked["deletion_approved"])
        self.assertEqual(select(raw,encode(report),b'{"candidate_id":"keep-baseline"}')["state"],"baseline_retained")
        for bad in (b'{"candidate_id":"line-1"}', b'{"candidate_id":"line-4"}',b'{"candidate_id":"line-3","delete":true}'):
            with self.assertRaises(ValueError):
                select(raw,encode(report),bad)
        with self.assertRaises(ValueError):
            select(raw+b"x",encode(report),b'{"candidate_id":"line-3"}')
