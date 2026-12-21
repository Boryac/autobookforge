import unittest
from unittest.mock import patch

from autobookforge.corrector.rule_engine import Correction
from autobookforge.llm.tasks import proofread


def edit(start, original="a", replacement="b"):
    return Correction(start, start + len(original), original, replacement, "rule", "test", 1.0)


class ProofreadOffsetMappingTests(unittest.TestCase):
    def test_many_fixes_sort_base_rules_once_without_mutating_tied_input(self):
        rules = [edit(8), edit(2, "a", "abc"), edit(2, "a", "x")]
        fixes = [edit(4), edit(5), edit(12)]
        with patch.object(proofread, "sorted", wraps=sorted, create=True) as sort:
            mapped = proofread.map_to_original(fixes, rules, "abcdefghijklmnop")
        self.assertEqual(sort.call_count, 1)
        self.assertEqual([(c.start, c.end, c.original) for c in mapped], [(2, 3, "c"), (2, 4, "cd"), (10, 11, "k")])
        self.assertEqual([rule.replacement for rule in rules], ["b", "abc", "x"])

    def test_empty_fixes_do_not_touch_unused_rules(self):
        class MustNotIterate:
            def __iter__(self):
                raise AssertionError("unused rules were inspected")

        self.assertEqual(proofread.map_to_original([], MustNotIterate(), ""), [])
