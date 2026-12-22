from hashlib import sha256
import unittest

from editorial_proposal import approve
from review_rule_corrections import inspect, encode, select_proposal


class RuleCorrectionReview(unittest.TestCase):
    def test_exact_author_selected_rule_proposal_and_advisory_only(self):
        raw = ("第一章 札记\r\n\r\n"
               "他迫不急待地翻开手记。\r\n"
               "作者一如继往地记录。\r\n"
               "迫不急待和迫不急待是同段两次示例。\r\n"
               "此处有《未闭合的题名。\r\n"
               "第一章 重复章题\r\n").encode("utf8")
        report = inspect(raw)
        self.assertEqual(report["source_sha256"], sha256(raw).hexdigest())
        self.assertFalse(report["publication_approved"])
        self.assertEqual(len(report["rule_candidates"]),2)
        self.assertGreaterEqual(report["rule_withheld"],2)
        self.assertTrue(report["paired_punctuation"]["findings"])
        self.assertTrue(report["structural_numbering"]["findings"])
        rows=report["rule_candidates"]
        self.assertEqual([r["original"] for r in rows],["迫不急待","一如继往"])
        proposal=select_proposal(raw,encode(report),[row["id"] for row in rows])
        revised=approve(raw,proposal)
        self.assertIn("迫不及待地翻开".encode(),revised)
        self.assertIn("一如既往地记录".encode(),revised)
        self.assertIn("迫不急待和迫不急待".encode(),revised)
        self.assertIn("《未闭合".encode(),revised)
        self.assertEqual(raw.count(b"\r\n"),revised.count(b"\r\n"))
        with self.assertRaises(ValueError):
            select_proposal(raw+b"x",encode(report),[rows[0]["id"]])
        with self.assertRaises(ValueError):
            select_proposal(raw,encode(report),[rows[0]["id"],rows[0]["id"]])
        report["rule_candidates"][0]["replacement"]="未知"
        with self.assertRaises(ValueError):
            select_proposal(raw,encode(report),[rows[0]["id"]])
