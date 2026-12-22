import unittest

from autobookforge.core.cleaner import prepare


class ProtectedLiteralRowsTest(unittest.TestCase):
    def test_protected_rows_survive_metadata_ads_reflow_indentation_and_embedded_bom(self):
        rows=[
            "\ufeff作者：不是书籍作者",
            "《保留书名》作者：原署名",
            "第一章 记录",
            "正文尚未写完",
            "  def sample(  value):    ",
            "    # 水印可能出现网址 https://example.org/discussion",
            "更多精彩 http://ads.example.org",
            "    value = '\ufeff保留'",
            "  ",
            "下一段仍在原位置。",
            "",
        ]
        requested=frozenset({0,4,5,7,8,10})
        result=prepare("\r\n".join(rows),filename="fixture.txt",protected_literal_rows=requested)
        mapping=result.protected_literal_line_map
        self.assertEqual(list(mapping),sorted(requested))
        self.assertEqual(len(set(mapping.values())),len(requested))
        self.assertEqual(result.meta.author,"原署名")
        self.assertEqual(result.stats.ads_removed,1)
        output=result.text.split("\n")
        self.assertEqual({raw:output[out] for raw,out in mapping.items()},{i:rows[i] for i in requested})
        self.assertEqual(mapping[10],len(output)-1)
        self.assertNotIn(rows[6],result.text)
        self.assertIn("正文尚未写完\n"+rows[4],result.text)

    def test_marks_only_requested_rows_under_source_line_endings(self):
        marker=chr(96)
        rows=["Chapter 1 Note",marker+"\ufeffmarkup"+marker,"","","A standalone \ufeffending."]
        raw="\r".join(rows)
        out=prepare(raw,paragraph_indent=False,protected_literal_rows=frozenset({2,3}))
        self.assertEqual(set(out.protected_literal_line_map),{2,3})
        self.assertEqual([out.text.split("\n")[out.protected_literal_line_map[i]] for i in (2,3)],["",""])
        self.assertEqual(out.protected_literal_line_map[3],out.protected_literal_line_map[2]+1)
        self.assertIn(rows[1],out.text)
        self.assertIn("A standalone ending.",out.text)
        self.assertEqual(out.text.count("\ufeff"),1)
        unchanged=prepare(raw,paragraph_indent=False)
        self.assertEqual(unchanged.protected_literal_line_map,{})
        for invalid in (frozenset({-1}),frozenset({5}),frozenset({True}),frozenset({"2"})):
            with self.assertRaises(ValueError):
                prepare(raw,protected_literal_rows=invalid)

    def test_literal_content_does_not_open_an_unscoped_fence(self):
        fence=chr(96)*3
        raw="\n".join(("Intro.",fence,"更多精彩 http://ads.example.org","Outro."))
        result=prepare(raw,paragraph_indent=False,protected_literal_rows=frozenset({1}))
        self.assertEqual(result.stats.ads_removed,1)
        self.assertEqual(result.text.split("\n")[result.protected_literal_line_map[1]],fence)
        self.assertIn("Outro.",result.text)
