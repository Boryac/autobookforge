from pathlib import Path
import unittest

from autobookforge.core.authored_chapter_scope import validate_explicit_chapter_numbering
from autobookforge.core.cleaner import prepare
from autobookforge.core.markers import CHAPTER, _iter_candidates, default_families, discover, load_families_from_yaml
from autobookforge.core.splitter import split_chapters
from autobookforge.core.textutil import cn_to_arabic


CONFIG=Path(__file__).resolve().parents[1]/"configs/chapter_patterns.yaml"
DIGITS="〇一二三四五六七八九"
SPECIAL={11:"壹壹",14:"十四",16:"十六",21:"二１",30:"三零",57:"５七",75:"柒拾伍",87:"八十七",100:"一〇〇"}
BODY="本段作者逐条记录手稿内容，不是章节标题。"


def source():
    titles=[]
    rows=[]
    for number in range(1,101):
        token=SPECIAL.get(number,"".join(DIGITS[int(digit)] for digit in str(number)))
        titles.append(f"第{token}回 原题{number}")
        rows.extend((titles[-1],"",BODY,""))
    return titles,rows


class ExplicitPositionalChapterNumbersTest(unittest.TestCase):
    def test_raw_and_cleaned_production_and_yaml_preserve_all_one_hundred_exact_boundaries(self):
        titles,lines=source()
        raw="\n".join(lines)
        cleaned=prepare(raw,filename="book.txt",paragraph_indent=False)
        for content in (lines,cleaned.text.split("\n")):
            exact=[i for i,row in enumerate(content) if row in set(titles)]
            self.assertEqual(len(exact),100)
            for families in (default_families(),load_families_from_yaml(str(CONFIG))):
                with self.subTest(cleaned=(content is not lines),n=len(families)):
                    candidates=[m for m in _iter_candidates(content,families) if m.kind==CHAPTER]
                    expected=list(zip(exact,range(1,101),titles,strict=True))
                    self.assertEqual([(m.line,m.number,m.raw) for m in candidates],expected)
                    picked=discover(content,families=families).markers
                    self.assertEqual([(m.line,m.number,m.raw) for m in picked],expected)
                    book=split_chapters("\n".join(content),book_title="Fixture",families=families)
                    self.assertEqual([(c.number,c.title) for c in book.chapters],list(zip(range(1,101),titles,strict=True)))
                    self.assertTrue(all(c.content==BODY for c in book.chapters))
                    validate_explicit_chapter_numbering("\n".join(content),families=families)

    def test_generic_numeral_semantics_and_weak_brackets_stay_unchanged(self):
        self.assertEqual(cn_to_arabic("一一"),1)
        self.assertEqual(cn_to_arabic("一〇"),0)
        self.assertEqual(cn_to_arabic("一百二十三"),123)
        self.assertEqual(cn_to_arabic("两百"),200)
        weak=_iter_candidates(["（一一）备选"],default_families())
        self.assertEqual([(m.family.name,m.number) for m in weak],[("chap_bracket_num",1)])
        explicit=_iter_candidates(["第零九回 回题","第〇〇回 零回","第一百二十三回 回题"],default_families())
        self.assertEqual([(m.number,m.raw) for m in explicit],[(9,"第零九回 回题"),(123,"第一百二十三回 回题")])
        headings=_iter_candidates(["第一〇卷 上册","《一〇》另题","第两百卷 末册"],default_families())
        self.assertEqual([(m.family.name,m.number) for m in headings],
                         [("vol_di",10),("chap_book_num",10),("vol_di",200)])
