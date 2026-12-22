"""Exercise the real local Chinese print-tool chain with synthetic, scoped inputs."""
from hashlib import sha256
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

try:
    import pymupdf as pdf
    from PIL import Image
except ImportError:
    pdf = None

from check_pdf_print_geometry import inspect_pdf
from check_print_handoff import check_handoff
from prepare_cover_wrap import prepare
from prepare_epub_print_proof import print_proof
from render_pdf_facing_proof import render_facing
from autobookforge.api.artifact_spine import inspect_epub_spine
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


@unittest.skipUnless(pdf is not None, "Existing PyMuPDF and Pillow required")
class LocalCjkPrintWorkflowTest(unittest.TestCase):
    def test_real_public_excerpt_to_match_and_facing_raster(self):
        font=Path(os.environ.get("WINDIR",r"C:\Windows"))/"Fonts"/"simhei.ttf"
        if not font.is_file():
            self.skipTest("Local Chinese TrueType test font unavailable.")
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            source,selection,interior=(root/name for name in ("source.epub","public.json","interior.pdf"))
            artwork,evidence,registry=(root/name for name in ("plate.png","evidence.txt","registry.json"))
            cover,spread=(root/name for name in ("front.png","spread.png"))
            exact="河畔的纸鸢飞得很高，放线的孩子沿着堤岸慢慢向北走。" * 50
            title="河岸记"
            build_epub(BookSplit("Private source title",[Chapter(0,title,exact+"\nPrivate neighboring text.")]),str(source))
            source_sha=digest(source)
            ordinal=next(p["ordinal"] for p in inspect_epub_spine(source.read_bytes(),source_sha)["spine"] if p["title"]==title)
            selection.write_text(json.dumps({"schema":"autobookforge.epub-public-excerpt-selection.v1","chapters":[
                {"ordinal":ordinal,"title":title,"paragraphs":[exact]}]},ensure_ascii=False),encoding="utf-8")
            Image.new("RGB",(680,420),(25,125,140)).save(artwork)
            Image.new("RGB",(360,490),(245,192,107)).save(cover)
            evidence.write_text("Private synthetic evidence note",encoding="utf-8")
            registry.write_text(json.dumps({"schema":"autobookforge.local-assets.v1","assets":{"river_plate":{
                "png":artwork.name,"png_sha256":digest(artwork),"evidence":evidence.name,"evidence_sha256":digest(evidence),
                "source_label":"Synthetic E2E fixture","credit":"示意图由校样作者绘制","human_use_scope":"local review only"}}},
                ensure_ascii=False),encoding="utf-8")

            trim_width,trim_height,bleed,spine="105","148","3","8"
            settings=(source,selection,source_sha,font,digest(font),trim_width,trim_height,"12",bleed,"4.3")
            illustration=(registry,"river_plate","local review only","河岸纸鸢示意图")
            plan=print_proof(*settings,illustration=illustration)
            self.assertFalse(interior.exists())
            completed=print_proof(*settings,illustration=illustration,accept=plan["accept"],output=interior)
            interior_sha=digest(interior)
            self.assertEqual(completed["output_sha256"],interior_sha)
            count=completed["page_count"]
            self.assertGreaterEqual(count,3)
            img_page=completed["illustration"]["page"]
            self.assertEqual(img_page,count)
            with pdf.open(interior) as doc:
                text=[]
                for i,page in enumerate(doc,1):
                    extracted=page.get_text("text",flags=pdf.TEXTFLAGS_TEXT|pdf.TEXT_INHIBIT_SPACES).splitlines()
                    self.assertEqual(extracted.pop(),f"Page {i}")
                    if i==img_page:
                        self.assertEqual(len(page.get_images()),1)
                        self.assertIn("河岸纸鸢示意图",extracted)
                        self.assertIn("Credit: 示意图由校样作者绘制",extracted)
                    else:
                        self.assertEqual(page.get_images(),[])
                        text.extend(extracted)
                self.assertEqual("".join(text[text.index(title)+1:]),exact)
            self.assertEqual(inspect_pdf(interior,interior_sha,trim_width,trim_height,bleed)["status"],"match")

            prepare(cover,"cover-wrap",front_sha256=digest(cover),trim_width_mm=trim_width,trim_height_mm=trim_height,
                    spine_mm=spine,bleed_mm=bleed,scope="Synthetic local print geometry")
            wrap,receipt=(root/"cover-wrap"/name for name in ("wrap-art.svg","receipt.json"))
            handoff=check_handoff(interior,wrap,receipt,pdf_sha=interior_sha,wrap_sha=digest(wrap),receipt_sha=digest(receipt),
                                  width=trim_width,height=trim_height,spine=spine,cover_bleed=bleed,interior_bleed=bleed,
                                  page_count=count)
            self.assertEqual((handoff["status"],handoff["page_count"]),("match",count))
            self.assertFalse(handoff["print_certified"])
            report=render_facing(interior,interior_sha,img_page-1,img_page,85,"8",spread)
            self.assertEqual(report["png_sha256"],digest(spread))
            self.assertEqual([page["page"] for page in report["geometry"]],[img_page-1,img_page])
            # Map exact PDF image center to its actual spread raster sample;
            # tests real exported illustration content, not just colored guides.
            image_box=completed["illustration"]["box_pt"]
            right=report["geometry"][1]["page_bounds_px"][0]
            x=right+round((image_box[0]+image_box[2])*85/144)
            y=round((image_box[1]+image_box[3])*85/144)
            png=pdf.Pixmap(spread)
            self.assertEqual(png.pixel(x,y),(25,125,140))
            self.assertEqual(digest(source),source_sha)
            self.assertEqual(digest(interior),interior_sha)
