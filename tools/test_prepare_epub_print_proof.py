from hashlib import sha256
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from PIL import Image

try:
    import pymupdf
except ImportError:
    pymupdf = None

from prepare_epub_print_proof import print_proof
from autobookforge.api.artifact_spine import inspect_epub_spine
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


@unittest.skipUnless(pymupdf is not None, "PyMuPDF runtime not installed")
class PrintProofTest(unittest.TestCase):
    def test_actual_han_pdf_selects_only_public_text_and_paginates(self):
        fonts = Path(os.environ.get("WINDIR", r"C:\Windows"))/"Fonts"
        font = fonts/"simhei.ttf"
        if not font.is_file():
            self.skipTest("Explicit local synthetic-fixture Han font unavailable.")
        with TemporaryDirectory() as directory:
            path = Path(directory)
            book, selection, output = (path/name for name in ("book.epub","selection.json","proof.pdf"))
            title="中文文字校样"
            paragraph="雨后的山谷又安静下来，石阶旁的树叶仍在滴水。" * 90
            build_epub(BookSplit("Private metadata",[Chapter(0,title,paragraph+"\nPrivate body.")]),str(book))
            raw=book.read_bytes()
            digest=sha256(raw).hexdigest()
            n=next(row["ordinal"] for row in inspect_epub_spine(raw,digest)["spine"] if row["title"]==title)
            selection.write_text(json.dumps({"schema":"autobookforge.epub-public-excerpt-selection.v1",
                "chapters":[{"ordinal":n,"title":title,"paragraphs":[paragraph]}]},ensure_ascii=False),encoding="utf-8")
            settings=(book,selection,digest,font,sha256(font.read_bytes()).hexdigest(),"105","148","12","3","4.3")
            latin=fonts/"arial.ttf"
            if latin.is_file():
                latin_settings=(*settings[:3],latin,sha256(latin.read_bytes()).hexdigest(),*settings[5:])
                with self.assertRaisesRegex(ValueError,"does not contain every authored glyph"):
                    print_proof(*latin_settings)
            plan=print_proof(*settings)
            self.assertGreater(plan["page_count"],1)
            self.assertFalse(output.exists())
            with self.assertRaises(ValueError):
                print_proof(*settings,output=output,accept="0"*64)
            self.assertFalse(output.exists())
            result=print_proof(*settings,output=output,accept=plan["accept"])
            self.assertFalse(result["print_certified"])
            self.assertEqual(result["output_sha256"],sha256(output.read_bytes()).hexdigest())
            with pymupdf.open(output) as doc:
                exact=[]
                for idx,page in enumerate(doc,1):
                    lines=page.get_text("text",flags=pymupdf.TEXTFLAGS_TEXT|pymupdf.TEXT_INHIBIT_SPACES).splitlines()
                    self.assertEqual(lines.pop(),f"Page {idx}")
                    exact.extend(lines)
                    self.assertEqual(page.rotation,0)
                title_index = exact.index(title)
                self.assertEqual(" ".join(exact[:title_index]),"Text proof - not approved for printing")
                self.assertEqual("".join(exact[title_index+1:]),paragraph)
            self.assertEqual(book.read_bytes(),raw)
            self.assertRaises(FileExistsError,print_proof,*settings,output=output,accept=plan["accept"])
            self.assertEqual(result["output_sha256"],sha256(output.read_bytes()).hexdigest())
            artwork=path/"approved.png"
            other_asset=path/"unselected.png"
            evidence=path/"evidence.txt"
            registry=path/"registry.json"
            art_pdf=path/"illustrated.pdf"
            Image.new("RGB",(540,420),(33,151,197)).save(artwork)
            Image.new("RGB",(512,512),(250,10,15)).save(other_asset)
            evidence.write_text("Private synthetic evidence not suitable for display.",encoding="utf-8")
            entry=lambda file: {"png":file.name,"evidence":evidence.name,
                "png_sha256":sha256(file.read_bytes()).hexdigest(),"evidence_sha256":sha256(evidence.read_bytes()).hexdigest(),
                "source_label":"Private evidence label","credit":"绘图说明","human_use_scope":"local proof only"}
            registry.write_text(json.dumps({"schema":"autobookforge.local-assets.v1",
                "assets":{"public_figure":entry(artwork),"forbidden":entry(other_asset)}},ensure_ascii=False),encoding="utf-8")
            illustration=(registry,"public_figure","local proof only","雨后石阶示意图")
            art_plan=print_proof(*settings,illustration=illustration)
            self.assertNotEqual(art_plan["accept"],plan["accept"])
            self.assertEqual(art_plan["page_count"],plan["page_count"]+1)
            with self.assertRaises(ValueError):
                print_proof(*settings,output=art_pdf,accept=plan["accept"],illustration=illustration)
            self.assertFalse(art_pdf.exists())
            art_record=print_proof(*settings,output=art_pdf,accept=art_plan["accept"],illustration=illustration)
            self.assertEqual(art_record["state"],"generated_local_illustrated_proof")
            with pymupdf.open(output) as text_doc,pymupdf.open(art_pdf) as art_doc:
                for original,continued in zip(text_doc,art_doc):
                    self.assertEqual(original.get_text(),continued.get_text())
                    self.assertEqual(continued.get_images(),[])
                last=art_doc[-1]
                self.assertEqual(len(last.get_images()),1)
                text=last.get_text()
                for expected_text in ("Registered illustration","雨后石阶示意图","Credit: 绘图说明"):
                    self.assertIn(expected_text,text)
                self.assertNotIn("Private",text)
                self.assertEqual((last.get_image_info()[0]["width"],last.get_image_info()[0]["height"]),(540,420))
            self.assertEqual(book.read_bytes(),raw)



if __name__=="__main__":
    unittest.main()
