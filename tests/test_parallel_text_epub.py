from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import build_epub
from autobookforge.core.parallel_text import ParallelText
from autobookforge.core.splitter import BookSplit, Chapter


class ParallelArchiveTest(unittest.TestCase):
    def test_source_then_translation_with_explicit_language_and_direction(self):
        pair = ParallelText(0, "旧信没有署名。", "لم تحمل الرسالة القديمة توقيعًا.", "zh-Hans", "ar", "ltr", "rtl")
        body = "卷前说明。\n" + pair.source + "\n\n" + pair.translation + "\n卷后说明。"
        book = BookSplit("一封旧信", [Chapter(0, "来信", body)])
        with TemporaryDirectory() as tmp:
            out = Path(tmp) / "parallel.epub"
            build_epub(book, str(out), parallel_text=pair, title_page=False)
            with ZipFile(out) as archive:
                root = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                css = archive.read("EPUB/style/main.css").decode()
        fields = list(root.find(".//{*}div[@class='chapter-body']"))
        self.assertEqual([node.tag.split("}")[-1] for node in fields], ["p", "div", "p"])
        columns = list(fields[1])
        self.assertEqual([node.text for node in columns], [pair.source, pair.translation])
        self.assertEqual([node.get("lang") for node in columns], ["zh-Hans", "ar"])
        self.assertEqual([node.get("{http://www.w3.org/XML/1998/namespace}lang") for node in columns],
                         ["zh-Hans", "ar"])
        self.assertEqual([node.get("dir") for node in columns], ["ltr", "rtl"])
        self.assertIn("@media (min-width: 40em)", css)
        self.assertIn("minmax(0, 1fr) minmax(0, 1fr)", css)

    def test_rejects_ambiguous_stale_or_invalid_language_before_writes(self):
        pair = ParallelText(0, "原文。", "Translation.", "zh-Hans", "en", "ltr", "ltr")
        cases = [(pair, "原文。\nTranslation.\n原文。\nTranslation."),
                 (pair, "原文。\nChanged."),
                 (ParallelText(0, "原文。", "Translation.", "zh-Hans", 'en"bad', "ltr", "ltr"),
                  "原文。\nTranslation.")]
        with TemporaryDirectory() as tmp:
            out = Path(tmp) / "absent" / "parallel.epub"
            for candidate, source in cases:
                with self.subTest(candidate=candidate, source=source):
                    with self.assertRaises(ValueError):
                        build_epub(BookSplit("题名", [Chapter(0, "来信", source)]),
                                   str(out), parallel_text=candidate)
                    self.assertFalse(out.parent.exists())
