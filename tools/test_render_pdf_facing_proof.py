from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

try:
    import pymupdf as pdf
except ImportError:
    pdf = None

from render_pdf_facing_proof import render_facing


@unittest.skipUnless(pdf is not None,"PyMuPDF required")
class FacingProofTest(unittest.TestCase):
    def test_actual_selected_pdf_rasters_and_physical_guides(self):
        with TemporaryDirectory() as scratch:
            path=Path(scratch)
            source,output=path/"source.pdf",path/"spread.png"
            with pdf.open() as doc:
                for width,color in [(288,(1,0,0)),(300,(0,0,1)),(312,(0,1,0))]:
                    page=doc.new_page(width=width,height=380)
                    page.draw_rect(pdf.Rect(30,40,90,90),color=color,fill=color)
                    doc.xref_set_key(page.xref,"CropBox",f"[0 0 {width} 380]")
                    doc.xref_set_key(page.xref,"TrimBox",f"[15 18 {width-15} 362]")
                    doc.xref_set_key(page.xref,"BleedBox",f"[6 6 {width-6} 374]")
                doc.save(source)
            raw=source.read_bytes()
            digest=sha256(raw).hexdigest()
            self.assertRaises(ValueError,render_facing,source,"0"*64,1,2,90,"8",output)
            self.assertRaises(ValueError,render_facing,source,digest,1,3,90,"8",output)
            self.assertFalse(output.exists())
            result=render_facing(source,digest,1,2,90,"8",output)
            self.assertFalse(result["print_certified"])
            self.assertEqual(result["source_sha256"],digest)
            self.assertEqual(result["png_sha256"],sha256(output.read_bytes()).hexdigest())
            left,right=result["geometry"]
            self.assertEqual([left["page"],right["page"]],[1,2])
            self.assertEqual(left["boxes_pt"]["TrimBox"],[15,18,273,362])
            image=pdf.Pixmap(output)
            self.assertEqual((image.width,image.height),(result["png_width"],result["png_height"]))
            self.assertEqual(image.pixel(75,83),(255,0,0))
            self.assertEqual(image.pixel(right["page_bounds_px"][0]+75,83),(0,0,255))
            x,y,_,_=left["trim_guide_px"]
            self.assertEqual(image.pixel(x+7,y),tuple(result["guides"]["trim_rgb"]))
            x,y,_,_=right["bleed_guide_px"]
            self.assertEqual(image.pixel(x+2,y),tuple(result["guides"]["bleed_rgb"]))
            self.assertEqual(image.pixel(result["binding_axis_px"],2),tuple(result["guides"]["binding_rgb"]))
            self.assertEqual(source.read_bytes(),raw)
            self.assertRaises(FileExistsError,render_facing,source,digest,1,2,90,"8",output)
            self.assertEqual(result["png_sha256"],sha256(output.read_bytes()).hexdigest())
            reversed_output=path/"right-to-left.png"
            reversed_result=render_facing(source,digest,2,1,90,"8",reversed_output)
            self.assertEqual([x["page"] for x in reversed_result["geometry"]],[2,1])
            self.assertEqual(pdf.Pixmap(reversed_output).pixel(75,83),(0,0,255))
            with pdf.open(source) as doc:
                doc[1].set_rotation(90)
                rotated=path/"rotated.pdf"
                doc.save(rotated)
            self.assertRaises(ValueError,render_facing,rotated,sha256(rotated.read_bytes()).hexdigest(),1,2,
                              90,"8",path/"must-not-exist.png")
            self.assertFalse((path/"must-not-exist.png").exists())
