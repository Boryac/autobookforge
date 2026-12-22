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


    def test_declared_recto_verso_on_exact_pdf_and_both_binding_edges(self):
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            source=root/"excerpt.pdf"
            with pdf.open() as document:
                colors=((1,0,0),(0,0,1),(0,1,0),(0,0,0),(1,.5,0))
                for color in colors:
                    page=document.new_page(width=280,height=360)
                    page.draw_rect(pdf.Rect(40,40,100,100),color=color,fill=color)
                    for name in ("CropBox","TrimBox","BleedBox"):
                        document.xref_set_key(page.xref,name,"[0 0 280 360]")
                document.set_page_labels([{"startpage":0,"prefix":"Excerpt-","style":"D","firstpagenum":21}])
                document.save(source)
            raw=source.read_bytes(); digest=sha256(raw).hexdigest()
            left=root/"left-binding.png"
            a=render_facing(source,digest,2,3,72,"6",left,
                            binding_edge="left",first_pdf_page="recto",chapter_openings=(1,3,5))
            p=a["logical_parity"]
            self.assertEqual(p["positions"],{"left":{"pdf_page":2,"side":"verso"},
                                              "right":{"pdf_page":3,"side":"recto"}})
            self.assertEqual(p["declared_recto_chapter_openings"],[1,3,5])
            self.assertEqual(pdf.Pixmap(left).pixel(60,60),(0,0,255))
            right=root/"right-binding.png"
            b=render_facing(source,digest,3,2,72,"6",right,
                            binding_edge="right",first_pdf_page="recto",chapter_openings=(3,))
            self.assertEqual(b["logical_parity"]["positions"]["left"],{"pdf_page":3,"side":"recto"})
            self.assertEqual(pdf.Pixmap(right).pixel(60,60),(0,255,0))
            excerpt=root/"starts-verso.png"
            c=render_facing(source,digest,1,2,72,"6",excerpt,
                            binding_edge="left",first_pdf_page="verso",chapter_openings=(2,4))
            self.assertEqual(c["logical_parity"]["positions"]["left"],{"pdf_page":1,"side":"verso"})
            self.assertEqual(pdf.Pixmap(excerpt).pixel(60,60),(255,0,0))
            self.assertFalse(c["print_certified"])
            self.assertEqual(source.read_bytes(),raw)
            reject=root/"rejected.png"
            for pair,config in (
                ((1,2),dict(binding_edge="left",first_pdf_page="recto")),
                ((3,2),dict(binding_edge="left",first_pdf_page="recto")),
                ((2,3),dict(binding_edge="right",first_pdf_page="recto")),
                ((2,3),dict(binding_edge="left",first_pdf_page="recto",chapter_openings=(2,))),
                ((2,3),dict(binding_edge="left",first_pdf_page="recto",chapter_openings=(3,3))),
                ((2,3),dict(binding_edge="left",first_pdf_page="recto",chapter_openings=(7,))),
                ((2,3),dict(binding_edge="left")),
                ((2,3),dict(chapter_openings=(1,))),
            ):
                with self.subTest(pair=pair,config=config),self.assertRaises(ValueError):
                    render_facing(source,digest,*pair,72,"6",reject,**config)
                self.assertFalse(reject.exists())
