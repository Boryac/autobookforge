from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
try:
    import pymupdf
except ImportError:
    pymupdf=None
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from prepare_epub_print_proof import print_proof

@unittest.skipUnless(pymupdf is not None, 'existing PyMuPDF required')
class EditorialPrintProfile(unittest.TestCase):
    def test_explicit_profile_binds_preview_and_actual_heading_hierarchy(self):
        font=Path(r"C:\Windows\Fonts\simhei.ttf")
        if not font.is_file():
            self.skipTest("local test font unavailable")
        with TemporaryDirectory() as folder:
            root=Path(folder);book=root/"source.epub";selection=root/"selection.json"
            titles=["河岸记","归岸记"]
            prose=["沿河走到石阶边，风穿过树影，把暮色轻轻写在纸上。","远处的灯亮起来，我们把原来的手记放回船舱。"]
            build_epub(BookSplit("合成示例",[Chapter(i,t,p) for i,(t,p) in enumerate(zip(titles,prose))]),str(book),title_page=False,page_ornament="none")
            selection.write_text(json.dumps({"schema":"autobookforge.epub-public-excerpt-selection.v1","chapters":[{"ordinal":i+2,"title":t,"paragraphs":[p]} for i,(t,p) in enumerate(zip(titles,prose))]},ensure_ascii=False),encoding="utf8")
            pin=sha256(book.read_bytes()).hexdigest()
            settings=(book,selection,pin,font,sha256(font.read_bytes()).hexdigest(),"130","190","14","3","4.3")
            plain=print_proof(*settings)
            plan=print_proof(*settings,profile="editorial")
            self.assertNotEqual(plain["accept"],plan["accept"])
            self.assertEqual(plan["profile"],"editorial")
            out=root/"editorial.pdf"
            with self.assertRaises(ValueError):
                print_proof(*settings,profile="editorial",accept=plain["accept"],output=out)
            self.assertFalse(out.exists())
            result=print_proof(*settings,profile="editorial",accept=plan["accept"],output=out)
            self.assertFalse(result["print_certified"])
            with pymupdf.open(out) as doc:
                spans=[span for page in doc for b in page.get_text("dict")["blocks"] for line in b.get("lines",[]) for span in line["spans"]]
                title_sizes=[span["size"] for span in spans if span["text"] in titles]
                body_sizes=[span["size"] for span in spans if any(span["text"] in p for p in prose)]
                self.assertEqual(len(title_sizes),2)
                self.assertGreaterEqual(len(body_sizes),2)
                self.assertGreater(min(title_sizes),max(body_sizes))
                self.assertEqual("".join(span["text"] for span in spans if span["text"] in titles or any(span["text"] in p for p in prose)),titles[0]+prose[0]+titles[1]+prose[1])
