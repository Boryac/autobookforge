import unittest

from autobookforge.core.authored_chapter_scope import validate_explicit_chapter_numbering


class AuthoredChapterScope(unittest.TestCase):
    def test_duplicate_and_backwards_explicit_labels_refused(self):
        with self.assertRaisesRegex(ValueError, "lines 5 and 9"):
            validate_explicit_chapter_numbering(
                "\ufeff第一章 晨塔\r\n\r\n甲。\r\n\r\n第二章 岸台\r\n\r\n乙。\r\n\r\n第二章 潮庭\r\n丙。\r\n第三章 南坡"
            )
        with self.assertRaisesRegex(ValueError, "lines 3 and 5"):
            validate_explicit_chapter_numbering("Chapter 1 First\nProse.\nChapter 4 Upper\nProse.\nChapter 3 Lower")

    def test_recognized_volume_reset_and_ordinary_works_pass(self):
        for source in (
            "第一卷 初\n第一章 晨塔\n甲。\n第二章 岸台\n乙。\n第二卷 续\n第一章 潮庭\n丙。\n第二章 南坡\n丁。",
            "第一章 晨塔\n甲。\n第三章 潮庭\n丙。",
            "序言\n一段正文。\n一、甲\n一、乙\n1. Alpha\n1. Beta",
            "Unauthored front matter\nA normal paragraph with no chapter label.",
        ):
            with self.subTest(source=source):
                self.assertIsNone(validate_explicit_chapter_numbering(source))

    def test_volume_boundary_does_not_excuse_reset_discarded_by_production(self):
        text = "第一卷 初\n第三章 岸台\n甲。\n第二卷 续\n第二章 潮庭\n乙。"
        with self.assertRaisesRegex(ValueError, "line 5 may be discarded"):
            validate_explicit_chapter_numbering(text)
