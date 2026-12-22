from pathlib import Path
import tempfile
import unittest
from zipfile import ZipFile

from autobookforge.core.authored_verse import AuthoredVerse
from autobookforge.core.epub_builder import build_epub, normalize_style, style_choices
from autobookforge.core.epub_baseline import compare
from autobookforge.core.splitter import BookSplit, Chapter


class VersefolioLayoutCandidateTest(unittest.TestCase):
    def test_actual_poetry_epub_preserves_hard_lines_stanzas_and_prose(self):
        self.assertEqual(normalize_style("诗笺"),"versefolio")
        self.assertEqual([p["id"] for p in style_choices()].count("versefolio"),1)
        stanzas=(("临水听风至","月色满归途"),("长街无一语","灯前人未眠"))
        prose="题记仍在原处。\n"+"\n".join(x for s in stanzas for x in s)+"\n后记在末尾。"
        book=BookSplit("灯下诗",[Chapter(0,"第一章 夜归",prose)])
        with tempfile.TemporaryDirectory() as tmp:
            d=Path(tmp)
            for style in ("literary","versefolio"):
                build_epub(book,str(d/f"{style}.epub"),style=style,title_page=False,page_ornament="none",
                           authored_verse=AuthoredVerse(0,stanzas))
            with ZipFile(d/"versefolio.epub") as z:
                css=z.read("EPUB/style/main.css").decode("utf8")
                self.assertIn(".chapter-body .authored-verse",css)
                self.assertIn("max-width: 27em",css)
                chapter=z.read("EPUB/chap_0000.xhtml")
                self.assertEqual(chapter.count(b'class="verse-stanza"'),2)
                self.assertEqual(chapter.count(b'class="verse-line"'),4)
                with ZipFile(d/"literary.epub") as baseline:
                    self.assertEqual(chapter,baseline.read("EPUB/chap_0000.xhtml"))
            self.assertEqual(compare((d/"literary.epub").read_bytes(),(d/"versefolio.epub").read_bytes())["state"],"matched_scope")