from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from review_entity_frequency import SCHEMA, chapter_counts, report

SOURCE = ("\ufeff阿岚 序言\r\n\r\n第一章 阿岚\r\n阿岚与岚见舟，舟舟走。\r\n\r\n"
          "第二章 舟\r\n舟等白菱，后来白菱和阿岚见面。\r\n").encode()
ENTITIES = [{"id": "lan", "name": "岚", "aliases": ["阿岚", "岚"]},
            {"id": "zhou", "name": "舟", "aliases": ["舟"]},
            {"id": "ling", "name": "白菱", "aliases": ["白菱"]}]


def sidecar(source=SOURCE, scope=(1, 2), entities=ENTITIES):
    return json.dumps({"schema": SCHEMA, "source_sha256": sha256(source).hexdigest(),
                       "chapters": list(scope), "entities": entities}).encode()


class EntityFrequency(unittest.TestCase):
    def test_real_cli_exact_scope_and_overlap_without_source_changes(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            src, declaration, output = [root / n for n in ("story.txt", "scope.json", "counts.json")]
            src.write_bytes(SOURCE)
            declaration.write_bytes(sidecar())
            cmd = [sys.executable, "-B", str(Path(__file__).with_name("review_entity_frequency.py")),
                   str(src), str(declaration), str(output)]
            subprocess.run(cmd, check=True, capture_output=True)
            original = output.read_bytes()
            results = json.loads(original)
            self.assertEqual(results["source_sha256"], sha256(SOURCE).hexdigest())
            first, second = results["chapters"]
            self.assertEqual([one["count"] for one in first["entities"]], [1, 3, 0])
            self.assertEqual([one["count"] for one in second["entities"]], [0, 1, 2])
            self.assertEqual(first["ambiguous_overlap_groups"], 1)
            self.assertEqual(second["withheld_literal_occurrences"], 2)
            self.assertEqual(src.read_bytes(), SOURCE)
            self.assertNotEqual(subprocess.run(cmd, capture_output=True).returncode, 0)
            self.assertEqual(output.read_bytes(), original)

    def test_scope_and_stale_or_missing_heading(self):
        chapter, = report(SOURCE, sidecar(scope=(2,)))["chapters"]
        self.assertEqual(chapter["chapter_ordinal"], 2)
        no_heading = "这是正文，未标章节。".encode()
        for source, manifest, reason in (
            (SOURCE + b"!", sidecar(), "exact current"),
            (SOURCE, sidecar(scope=(1, 1)), "distinct explicit"),
            (SOURCE, sidecar(scope=(3,)), "selected ordinals"),
            (no_heading, sidecar(no_heading, (1,)), "selected ordinals"),
        ):
            with self.assertRaisesRegex(ValueError, reason):
                report(source, manifest)

    def test_rejects_duplicate_heading_before_counting_any_chapter(self):
        broken = "第一章 门\n岚\n第二章 路\n岚\n第二章 重\n舟\n第三章 尾\n岚".encode()
        for selected in ((1, 2, 3), (1,), (2,)):
            with self.subTest(selected=selected), self.assertRaisesRegex(ValueError, "unambiguous"):
                report(broken, sidecar(broken, selected))

    def test_volume_resets_preserve_global_ordinals_and_heading_exclusion(self):
        raw = "第一卷 舟\n第一章 岚\n舟\n第二章 舟\n岚\n第二卷 舟\n第一章 舟\n白菱".encode()
        data = report(raw, sidecar(raw, (2, 3)))
        self.assertEqual([(c["chapter_ordinal"], c["printed_chapter_number"], c["volume_heading_line"])
                          for c in data["chapters"]], [(2, 2, 1), (3, 1, 6)])
        self.assertEqual([[e["count"] for e in c["entities"]] for c in data["chapters"]], [[1, 0, 0], [0, 0, 1]])


    def test_same_alias_cross_entity_self_overlap_and_scan_budget(self):
        counts, groups, withheld, observed = chapter_counts(
            "舟舟舟", [("a", "舟舟"), ("b", "舟")], 10,
        )
        self.assertEqual((dict(counts), groups, withheld, observed), ({}, 1, 5, 5))
        counts, groups, withheld, observed = chapter_counts("舟舟", [("a", "舟"), ("b", "舟")], 10)
        self.assertEqual((dict(counts), groups, withheld, observed), ({}, 2, 4, 4))
        with self.assertRaisesRegex(ValueError, "budget"):
            chapter_counts("舟舟", [("a", "舟")], 1)
