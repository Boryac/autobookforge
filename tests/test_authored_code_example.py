import json
from unittest import TestCase
from xml.etree import ElementTree as ET
from autobookforge.core.authored_code_example import (
    AuthoredCodeExample, parse_authored_code_example, locate_authored_code_example, render_authored_code_example)
from autobookforge.core.splitter import Chapter, BookSplit

SPEC=AuthoredCodeExample(0,"示例一：保留原始符号",("  value = '<&>'","","\tprint(value)  "),"核对输出时，请对照原始输入。")
ROWS=["前文保持。",SPEC.caption,"","~~~~python",*SPEC.code_rows,"~~~~","",SPEC.note,"后文保持。"]

class AuthoredCodeExampleTest(TestCase):
    def test_exact_fence_source_span_and_semantic_view(self):
        book=BookSplit("技术札记",[Chapter(0,"第一章","\n".join(ROWS))])
        span=locate_authored_code_example(book,SPEC)
        self.assertEqual((span.first,span.opener,span.closer,span.last),(1,3,7,9))
        fragment=ET.fromstring(render_authored_code_example(SPEC))
        self.assertEqual([x.tag for x in fragment],["h2","pre","p"])
        self.assertEqual(fragment[1].find("code").text,"\n".join(SPEC.code_rows)+"\n")
        self.assertEqual(fragment[2].text,SPEC.note)
        self.assertTrue(book.chapters[0].content.startswith("前文保持。"))
        self.assertTrue(book.chapters[0].content.endswith("后文保持。"))

    def test_ambiguous_or_wrong_code_cannot_be_selected(self):
        for rows in (ROWS+[""]+ROWS, [x for x in ROWS if x!=SPEC.note],
                     ["changed" if x==SPEC.code_rows[0] else x for x in ROWS]):
            with self.subTest(rows=rows),self.assertRaises(ValueError):
                locate_authored_code_example(BookSplit("甲",[Chapter(0,"第一章","\n".join(rows))]),SPEC)

    def test_bounded_exact_json(self):
        value={"chapter_index":0,"caption":SPEC.caption,"code_rows":list(SPEC.code_rows),"note":SPEC.note}
        self.assertEqual(parse_authored_code_example(json.dumps(value).encode()),SPEC)
        for broken in (dict(value,chapter_index=True),dict(value,code_rows=["x\nx"]),dict(value,note=""),dict(value,extra=True)):
            with self.subTest(broken=broken),self.assertRaises(ValueError):
                parse_authored_code_example(json.dumps(broken).encode())
