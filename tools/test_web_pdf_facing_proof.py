from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest import TestCase, skipUnless

try:
    import pymupdf as pdf
except ImportError:
    pdf = None


CLI = Path(__file__).with_name("render_pdf_facing_proof.py")


@skipUnless(pdf is not None, "existing PyMuPDF runtime required")
class WebPdfFacingProofTest(TestCase):
    def test_exact_web_style_cli_raster_page_positions_guides_and_no_overwrite(self):
        with TemporaryDirectory() as scratch:
            directory = Path(scratch)
            original, output = directory/"book proof.pdf", directory/"facing proof.png"
            with pdf.open() as document:
                for color in ((1,0,0),(0,0,1),(0,1,0)):
                    page=document.new_page(width=280,height=360)
                    page.draw_rect(pdf.Rect(40,40,100,100),color=color,fill=color)
                    document.xref_set_key(page.xref,"CropBox","[0 0 280 360]")
                    document.xref_set_key(page.xref,"TrimBox","[12 14 268 346]")
                    document.xref_set_key(page.xref,"BleedBox","[6 7 274 353]")
                document.save(original)
            source=original.read_bytes()
            pin=sha256(source).hexdigest()
            args=[sys.executable,"-X","utf8","-B",str(CLI),"--sha256",pin,"--left","3","--right","2","--dpi","72",
                  "--binding-gutter-mm","6","--binding-edge","right","--first-pdf-page","recto","--chapter-opening","3",
                  "--",str(original),str(output)]
            actual=subprocess.run(args,check=True,capture_output=True,timeout=20)
            proof=json.loads(actual.stdout)
            image=pdf.Pixmap(output)
            proof_bytes=output.read_bytes()
            self.assertEqual(proof["png_sha256"],sha256(proof_bytes).hexdigest())
            self.assertEqual(proof["source_sha256"],pin)
            self.assertEqual((proof["png_width"],proof["png_height"]),(577,360))
            self.assertEqual([row["page"] for row in proof["geometry"]],[3,2])
            self.assertEqual(proof["logical_parity"]["declared_recto_chapter_openings"],[3])
            self.assertFalse(proof["print_certified"])
            self.assertEqual(image.pixel(60,60),(0,255,0))
            self.assertEqual(image.pixel(297+60,60),(0,0,255))
            x,y,_,_=proof["geometry"][0]["trim_guide_px"]
            self.assertEqual(image.pixel(x+4,y),tuple(proof["guides"]["trim_rgb"]))
            x,y,_,_=proof["geometry"][1]["bleed_guide_px"]
            self.assertEqual(image.pixel(x+2,y),tuple(proof["guides"]["bleed_rgb"]))
            self.assertEqual(image.pixel(proof["binding_axis_px"],2),tuple(proof["guides"]["binding_rgb"]))
            duplicate=subprocess.run(args,check=False,capture_output=True,timeout=20)
            self.assertNotEqual(duplicate.returncode,0)
            self.assertEqual(output.read_bytes(),proof_bytes)
            self.assertEqual(original.read_bytes(),source)
