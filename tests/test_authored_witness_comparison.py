from dataclasses import replace
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET

from autobookforge.core.authored_witness_comparison import (
    WITNESS_COMPARISON_MANIFEST_LIMIT, AuthoredWitnessComparison, WitnessDecision, WitnessReading,
    authored_witness_rows, load_authored_witness_comparison, parse_authored_witness_comparison,
    prepare_authored_witness_comparison,
)
from autobookforge.core.splitter import BookSplit, Chapter


class AuthoredWitnessComparisonTest(unittest.TestCase):
    def setUp(self):
        self.spec = AuthoredWitnessComparison(0, "第七行：<原字>",
            (WitnessReading("卷首抄本 & 校签", "柳过石桥东。"),
             WitnessReading("刊刻本", "柳过石桥西。")),
            WitnessDecision("并录，不代改。", "影印页无从判断孰先。"))

    def test_source_bound_readings_order_and_explicit_decision_with_literal_escape(self):
        rows = authored_witness_rows(self.spec)
        body = "\n".join(("原稿前言。", *rows[:3], "", *rows[3:], "原稿后记。"))
        book = BookSplit("小校本", [Chapter(0, "第七行", body), Chapter(1, "附记", "附记保留。")])
        blocks = prepare_authored_witness_comparison(book, self.spec)
        self.assertEqual(list(blocks), [1, 2, 3, 5, 6, 7, 8])
        self.assertTrue(all(blocks[i] == "" for i in (2, 3, 5, 6, 7, 8)))
        self.assertEqual(book.chapters[0].content, body)
        fragment = blocks[1]
        self.assertIn("&lt;原字&gt;", fragment)
        self.assertIn("&amp; 校签", fragment)
        parsed = ET.fromstring(fragment)
        self.assertEqual(parsed.get("aria-labelledby"), parsed[0].get("id"))
        self.assertEqual(parsed[0].text, self.spec.heading)
        for node, witness in zip(parsed[1:3], self.spec.witnesses):
            self.assertEqual(node.get("aria-labelledby"), node[0].get("id"))
            self.assertEqual([node[0].text, node[1].text], [witness.label, witness.reading])
        self.assertEqual(parsed[3].tag, "aside")
        self.assertEqual(parsed[3].get("aria-labelledby"), parsed[3][0].get("id"))
        self.assertEqual([node.text for node in parsed[3][1:]], [self.spec.decision.statement, self.spec.decision.reason])

    def test_unresolved_stays_unresolved_and_missing_ambiguous_sources_fail(self):
        spec = replace(self.spec, decision=None)
        rows = authored_witness_rows(spec)
        body = "\n".join(rows)
        def book(text):
            return BookSplit("小校本", [Chapter(0, "第七行", text)])
        parsed = ET.fromstring(prepare_authored_witness_comparison(book(body), spec)[0])
        self.assertIsNone(parsed.find("aside"))
        self.assertEqual(len(parsed), 3)
        for bad in (body + "\n\n" + body, " " + body, body.replace("西", "南"), "\n".join((*rows[:2], "边页", *rows[2:]))):
            with self.subTest(text=bad), self.assertRaisesRegex(ValueError, "one exact contiguous match"):
                prepare_authored_witness_comparison(book(bad), spec)
        with self.assertRaisesRegex(ValueError, "exact chapter"):
            prepare_authored_witness_comparison(book(body), replace(spec, chapter_index=1))

    def test_manifest_requires_strict_roles_types_limits_and_distinct_witnesses(self):
        base = {"chapter_index": 0, "heading": self.spec.heading,
                "witnesses": [vars(witness) for witness in self.spec.witnesses]}
        valid = base | {"decision": vars(self.spec.decision)}
        def encoded(value):
            return json.dumps(value, ensure_ascii=False).encode()
        self.assertEqual(parse_authored_witness_comparison(encoded(valid)), self.spec)
        self.assertIsNone(parse_authored_witness_comparison(encoded(base)).decision)
        for bad in (base | {"decision": None}, base | {"decision": {"statement": "选前条"}},
                    base | {"guess": True}, base | {"chapter_index": True}, base | {"heading": "加\n行"},
                    base | {"heading": "\u202e换行"}, base | {"heading": "长" * 141},
                    base | {"witnesses": [base["witnesses"][0], base["witnesses"][0]]},
                    base | {"witnesses": [base["witnesses"][0], {"label": "异文", "reading": self.spec.witnesses[0].reading}]},
                    base | {"witnesses": [base["witnesses"][0], {"label": "异文", "reading": "长" * 601}]}):
            with self.assertRaises(ValueError):
                parse_authored_witness_comparison(encoded(bad))
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            parse_authored_witness_comparison(encoded(valid).replace(b'"chapter_index": 0', b'"chapter_index": 0, "chapter_index": 1'))
        with self.assertRaisesRegex(ValueError, "bounds"):
            parse_authored_witness_comparison(b"x" * (WITNESS_COMPARISON_MANIFEST_LIMIT + 1))
        with TemporaryDirectory() as scratch:
            path = Path(scratch) / "edition.json"
            path.write_bytes(encoded(valid))
            self.assertEqual(load_authored_witness_comparison(path), self.spec)
            path = path.with_suffix(".txt")
            path.write_bytes(encoded(valid))
            with self.assertRaisesRegex(ValueError, "local JSON"):
                load_authored_witness_comparison(path)
