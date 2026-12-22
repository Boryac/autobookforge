from pathlib import Path
import unittest

from autobookforge.core.cleaner import prepare
from autobookforge.core.markers import discover, load_families_from_yaml
from autobookforge.core.splitter import split_chapters


CONFIG=Path(__file__).resolve().parents[1]/"configs/chapter_patterns.yaml"
NARRATIVE="序列还没排好，众人各取一枚签子，又退到廊下，望着雨点，后来什么也没说。"
INTRO="第一回 归来\n\n钟声已经响过，抄录仍在继续。\n\n第二回 入夜\n\n他先把前一页的墨迹擦干。"
OUTRO="这一段记录仍然留在第二回的正文。"


class SpecialHeadingBoundaryTest(unittest.TestCase):
    def test_directly_joined_unframed_sequence_prose_is_not_a_third_chapter(self):
        source="\n".join((INTRO,"新来的抄书人安静地站在灯下。",
                          "桌边留有两封待核对的信。",NARRATIVE,OUTRO))
        self.assertEqual(len(NARRATIVE),35)
        self.assertEqual(NARRATIVE.count("，")+NARRATIVE.count("。"),5)
        for families in (None,load_families_from_yaml(str(CONFIG))):
            with self.subTest(configured=bool(families)):
                cleaned=prepare(source,filename="story.txt",paragraph_indent=False)
                chapters=split_chapters(cleaned.text,book_title="Sample",families=families).chapters
                self.assertEqual([chapter.title for chapter in chapters],["第一回 归来","第二回 入夜"])
                self.assertIn(NARRATIVE,chapters[-1].content)
                self.assertEqual(chapters[-1].content.count(NARRATIVE),1)
                self.assertIn(OUTRO,chapters[-1].content)

    def test_standalone_delimited_and_framed_matter_is_not_changed(self):
        for heading in ("序","序：整理记","序 初稿记","序抄本回顾","序章 旧书","后记：复查"):
            with self.subTest(heading=heading):
                source="\n".join((INTRO,"",heading,OUTRO))
                markers=discover(source.split("\n")).markers
                self.assertIn(heading,[row.raw for row in markers if row.family.name=="chap_special"])
