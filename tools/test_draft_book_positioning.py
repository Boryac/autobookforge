from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from draft_book_positioning import MAX_COPY, draft


FACTS = {
    "title": "河桥手记",
    "genre": "观察笔记",
    "summary": "书稿记录三次沿河散步时写下的观察。",
    "approved_features": ["三则手绘地图图注", "两段现场观察记录"],
    "desired_audience": "想尝试记录日常散步的人",
}


def data(obj=FACTS):
    return (json.dumps(obj, ensure_ascii=False, indent=2) + "\n").encode()


class DraftBookPositioningTests(unittest.TestCase):
    def test_two_exact_deterministic_layouts_only_reuse_author_facts(self):
        raw = data()
        report = draft(raw)
        self.assertEqual(report, draft(raw))
        self.assertEqual(report["fact_sheet_sha256"], sha256(raw).hexdigest())
        self.assertEqual(report["state"], "review_only_author_approval_required")
        self.assertEqual(report["facts"], FACTS)
        first, second = (row["copy"] for row in report["candidates"])
        self.assertTrue(first.startswith("《河桥手记》"))
        self.assertTrue(second.startswith("作者希望写给：想尝试记录日常散步的人"))
        for line in (*FACTS["approved_features"], FACTS["title"], FACTS["genre"], FACTS["summary"], FACTS["desired_audience"]):
            self.assertIn(line, first)
            self.assertIn(line, second)
        for candidate in (first, second):
            self.assertLessEqual(len(candidate), MAX_COPY)
            self.assertFalse(any(term in candidate for term in ("第一", "畅销", "五星", "口碑", "销量")))

    def test_missing_limits_unknown_fields_and_control_characters_refuse(self):
        no_summary = {key: value for key, value in FACTS.items() if key != "summary"}
        for bad in (no_summary, {**FACTS, "claimed_sales": 100_000}, {**FACTS, "summary": "字" * 261},
                    {**FACTS, "approved_features": ["重复", "重复"]},
                    {**FACTS, "desired_audience": "另起一行\n", "title": " 照排"},
                    {**FACTS, "genre": "古籍\u202eabcdef"}):
            with self.assertRaises(ValueError):
                draft(data(bad))
        with self.assertRaisesRegex(ValueError, "duplicate"):
            draft(b'{"title":"A","title":"B"}')

    def test_real_cli_writes_new_report_never_replaces_source_or_older_draft(self):
        with TemporaryDirectory() as root:
            facts, out = Path(root) / "facts.json", Path(root) / "review.json"
            facts.write_bytes(data())
            tool = Path(__file__).with_name("draft_book_positioning.py")
            command = [sys.executable, "-X", "utf8", "-B", str(tool), str(facts)]
            self.assertEqual(subprocess.run([*command, str(out)], capture_output=True).returncode, 0)
            frozen = out.read_bytes()
            self.assertEqual(len(json.loads(frozen)["candidates"]), 2)
            self.assertEqual(subprocess.run([*command, str(out)], capture_output=True).returncode, 1)
            self.assertEqual(subprocess.run([*command, str(facts)], capture_output=True).returncode, 1)
            self.assertEqual(facts.read_bytes(), data())
            self.assertEqual(out.read_bytes(), frozen)
