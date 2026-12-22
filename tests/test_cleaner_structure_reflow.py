import unittest

from autobookforge.core.boilerplate import BookMeta, fenced_code_rows
from autobookforge.core.cleaner import prepare


class StructuredReflowTest(unittest.TestCase):
    def test_explicit_dialogue_preserves_turns_without_disabling_plain_wrap(self):
        cases = (
            ("甲：拿好信\n乙：我会记住", "甲：拿好信\n乙：我会记住"),
            ("简青：把谱给我\n小林：就在这里", "简青：把谱给我\n小林：就在这里"),
            ("记录还没写完\n旁白：巡夜的人走远\n他静静等候。", "记录还没写完\n旁白：巡夜的人走远\n他静静等候。"),
            ("门还没开，他本想\n先敲一次再进去。", "门还没开，他本想先敲一次再进去。"),
        )
        for raw,want in cases:
            with self.subTest(raw=raw):
                self.assertEqual(self.reflow(raw),want)

    def test_verse_pairs_only_preserve_candidate_boundaries_without_authoring_content(self):
        for verse in ("春江潮水连海平\n海上明月共潮生", "明月松间照，\n清泉石上流",
                      "春江潮水连海平\n海上明月共潮生\n滟滟随波千万里"):
            self.assertEqual(self.reflow(verse),verse)
        self.assertEqual(self.reflow("走到渡口后\n他终于记起半路遇到了谁。"),"走到渡口后他终于记起半路遇到了谁。")
        self.assertEqual(self.reflow("第一章 断行\n他走上了\n空无一人的码头。"),
                         "第一章 断行\n他走上了空无一人的码头。")

    def test_formula_fences_math_lines_and_backticked_code_are_literal_boundaries(self):
        forms = (
            "x² + y²\n= r²",
            "在这条公式之前\n$$\n    a  = b\n\n    c = d\n$$\n接下来继续讲。",
            "开头没有句号\n\\[\n  x = 2   + 3\n\\]\n结束。",
            "说明未完\n    key = `a  b`   # keep alignment\n仍在说明。",
        )
        for raw in forms:
            with self.subTest(raw=raw):
                self.assertEqual(self.reflow(raw),raw)
        source="$$\r\n上一章 下一章 返回目录\r\n$$\r\n上一章 下一章 返回目录"
        self.assertEqual(list(fenced_code_rows(source.split("\n"))),[0,1,2])
        prepared=prepare(source,meta=BookMeta(),paragraph_indent=False)
        self.assertEqual(prepared.text,"$$\n上一章 下一章 返回目录\n$$")
        self.assertEqual(prepared.stats.ads_removed,1)

    def test_txt_literal_entities_are_not_silently_decoded(self):
        original="原书将 &amp; 和 &lt; 写成实体。"
        self.assertEqual(self.reflow(original),original)

    def reflow(self,text):
        return prepare(text,meta=BookMeta(),paragraph_indent=False,
                       smart_linebreak=True,normalize_spaces=True).text
