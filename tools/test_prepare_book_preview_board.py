from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit,Chapter
from prepare_book_preview_board import build_book_board
from prepare_layout_preview_board import gallery


class BookPreview(unittest.TestCase):
    def test_exact_complete_spine_and_no_overwrite(self):
        with TemporaryDirectory() as folder:
            root=Path(folder)
            epub=root/"book.epub"
            build_epub(BookSplit("Study",[Chapter(0,"Opening","Authored first paragraph."),
              Chapter(1,"Ending","Authored second paragraph.")]),str(epub),title_page=True,page_ornament="none")
            pin=sha256(epub.read_bytes()).hexdigest()
            dest=root/"review.html"
            result=build_book_board(root,epub,pin,dest)
            self.assertEqual(result["spine_count"],4)
            self.assertTrue(result["complete_spine"])
            self.assertFalse(result["visual_verified"])
            self.assertEqual(result["epub_sha256"],pin)
            self.assertIn(b"Authored first paragraph.",dest.read_bytes())
            self.assertIn(b"Authored second paragraph.",dest.read_bytes())
            with self.assertRaises(ValueError):
                build_book_board(root,epub,"0"*64,root/"bad.html")
            self.assertFalse((root/"bad.html").exists())
            with self.assertRaises(ValueError):
                build_book_board(root,epub,pin,dest)

    def test_json_payload_does_not_break_script_context(self):
        row={"label":"a</script>","style":"item","sha256":"0"*64,"spine_ordinal":1,"css_on":"<p>x</p>","css_off":"<p>x</p>"}
        packed=gallery([row],whole_book=True)
        self.assertNotIn(b'a</script>',packed)
        self.assertIn(b'a\\u003c/script>',packed)
