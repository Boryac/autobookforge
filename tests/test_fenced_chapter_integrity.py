from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
import re
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_chapter_scope import validate_explicit_chapter_numbering
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.markers import CHAPTER, MarkerFamily, default_families, discover
from autobookforge.core.splitter import split_chapters


TICK=chr(96)
CODE_ROWS=("第九章 示例章号","第十二卷 示例卷号","1.2 示例章节",
           "    print('& < >')",TICK*3,"Chapter 99 Fake from code","# Chapter 78 Markdown feature")
CLOSED="\n".join((TICK*4+"text",*CODE_ROWS,TICK*4))
TITLE=("第一章 开始","第二章 尾声")
PROSE="这一段正文独立出现，它不属于代码。"
SOURCE="\n\n".join((TITLE[0],PROSE,CLOSED,PROSE,TITLE[1],"作者继续在正文中说明。"))


class FencedChapterIntegrityTest(unittest.TestCase):
    def test_explicit_and_subdivision_candidates_ignore_only_matched_code(self):
        for limit in (50000,55):
            with self.subTest(max_chars=limit):
                book=split_chapters(SOURCE,book_title="Fixture",max_chapter_length=limit)
                self.assertEqual([chapter.title for chapter in book.chapters],list(TITLE))
                self.assertEqual(book.chapters[0].content,"\n\n".join((PROSE,CLOSED,PROSE)))
                self.assertEqual(book.chapters[1].content,"作者继续在正文中说明。")
        validate_explicit_chapter_numbering(SOURCE)

    def test_configured_hash_chapter_matcher_cannot_see_inside_closed_block(self):
        custom=MarkerFamily("custom_hash",CHAPTER,95,re.compile(r"^# Chapter ([0-9]+) (.+)$"),label="Chapter {}")
        self.assertTrue(custom.pattern.match(CODE_ROWS[-1]))
        needles=discover(SOURCE.splitlines(),families=[custom,*default_families()],max_chapter_length=55).markers
        self.assertEqual([m.raw for m in needles],list(TITLE))

    def test_scene_fallback_and_nonclosing_fences_do_not_infer_code(self):
        scene_rows=["窗边一幕","深夜路灯","雨后纸窗","最后一页","钟楼之外","屋瓦滴水"]
        source="\n".join(("~~~","",*sum(([scene,""] for scene in scene_rows),[]),"~~~"))
        self.assertEqual(discover(source.splitlines()).markers,[])
        whole=split_chapters(source,book_title="Fixture")
        self.assertEqual(whole.chapters[0].content,source)
        unclosed="\n\n".join((TITLE[0],PROSE,TICK*3+"text",PROSE,TITLE[1],PROSE))
        self.assertEqual([row.title for row in split_chapters(unclosed).chapters],list(TITLE))

    def test_same_exact_complete_range_matches_native_epub_code_body(self):
        from autobookforge.core.literal_fences import closed_code_fences
        self.assertEqual(closed_code_fences(CLOSED.splitlines()),{0:len(CODE_ROWS)+1})
        invalid=TICK*3+"bad"+TICK+"info"
        self.assertEqual(closed_code_fences([invalid,"script",TICK*3]),{})
        self.assertEqual(closed_code_fences(["Literal "+TICK*3+" inline","script",TICK*3]),{})
        self.assertEqual(closed_code_fences([" ~~~txt","sample","  ~~~~\t"]),{0:2})
        with TemporaryDirectory() as root:
            target=Path(root)/"fixture.epub"
            book=split_chapters(SOURCE,book_title="Fixture",max_chapter_length=55)
            build_epub(book,str(target),title_page=False)
            with ZipFile(target) as archive:
                self.assertNotIn("EPUB/chap_0002.xhtml",archive.namelist())
                first=ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                second=ET.fromstring(archive.read("EPUB/chap_0001.xhtml"))
            self.assertEqual(first.findtext(".//{*}pre/{*}code"),"\n".join(CODE_ROWS)+"\n")
            self.assertIsNone(second.find(".//{*}pre"))
