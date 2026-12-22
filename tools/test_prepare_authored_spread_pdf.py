from hashlib import sha256
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from PIL import Image

try:
    import pymupdf
except ImportError:
    pymupdf = None

from prepare_authored_spread_pdf import authored_spread
from render_pdf_facing_proof import render_facing


@unittest.skipUnless(pymupdf is not None, "existing PyMuPDF runtime required")
class AuthoredSpreadTest(unittest.TestCase):
    def test_rendered_pdf_pages_join_pinned_art_at_exact_center_pixels(self):
        with TemporaryDirectory() as out:
            root = Path(out)
            source, output = root/"spread.png", root/"spread.pdf"
            im = Image.new("RGB", (400, 300), (37, 83, 121))
            im.paste((179, 98, 41), (200, 0, 400, 300))
            im.paste((39, 151, 80), (177, 30, 236, 70))
            im.paste((230, 224, 156), (99, 90, 310, 105))
            im.save(source)
            original = source.read_bytes()
            pin = sha256(original).hexdigest()
            plan = authored_spread(source, pin, "70", "105")
            self.assertEqual(plan["seam_source_x_px"], 200)
            self.assertEqual([row["source_box_px"] for row in plan["pages"]],
                             [[0, 0, 200, 300], [200, 0, 400, 300]])
            self.assertFalse(output.exists())
            with self.assertRaises(ValueError):
                authored_spread(source,pin,"70","105",output=output,accept="0"*64)
            self.assertFalse(output.exists())
            receipt = authored_spread(source,pin,"70","105",output=output,accept=plan["accept"])
            self.assertFalse(receipt["print_certified"])
            self.assertEqual(receipt["output_sha256"],sha256(output.read_bytes()).hexdigest())
            self.assertEqual(source.read_bytes(), original)
            self.assertLess(output.stat().st_size,100_000)
            with pymupdf.open(output) as doc:
                self.assertEqual(doc.page_count,2)
                glued=Image.new("RGB",im.size)
                for i,page in enumerate(doc):
                    self.assertEqual(page.cropbox,page.trimbox)
                    self.assertEqual(page.bleedbox,page.trimbox)
                    self.assertFalse(page.get_links())
                    xref, = [row[0] for row in page.get_images()]
                    placement, = page.get_image_rects(xref)
                    self.assertTrue(all(abs(a-b) <= .01 for a,b in zip(placement,page.rect,strict=True)))
                    with Image.open(BytesIO(doc.extract_image(xref)["image"])) as embedded:
                        self.assertEqual(embedded.size,(200,300))
                        glued.paste(embedded.convert("RGB"), (200*i,0))
                    raster=page.get_pixmap()
                    self.assertEqual(raster.pixel(33,160), (37,83,121) if i==0 else (179,98,41))
                self.assertEqual(glued.tobytes(), im.tobytes())
            facing=root/"facing.png"
            report=render_facing(output,receipt["output_sha256"],1,2,72,"5",facing)
            self.assertGreater(report["binding_gutter_px"],0)
            self.assertFalse(report["print_certified"])
            frozen=output.read_bytes()
            with self.assertRaises(FileExistsError):
                authored_spread(source,pin,"70","105",output=output,accept=plan["accept"])
            self.assertEqual(output.read_bytes(),frozen)

    def test_holds_aspect_rotation_alpha_stale_and_output_collision(self):
        with TemporaryDirectory() as out:
            root=Path(out)
            source, target=root/"spread.png", root/"withheld.pdf"
            def write(mode, size, **kwargs):
                Image.new(mode,size).save(source,**kwargs)
                return sha256(source.read_bytes()).hexdigest()
            pin=write("RGB",(400,300))
            plan=authored_spread(source,pin,"70","105")
            for args in ((pin,"71","105"),(pin,"0","105"),("0"*64,"70","105")):
                with self.assertRaises(ValueError):
                    authored_spread(source,*args,output=target,accept=plan["accept"])
                self.assertFalse(target.exists())
            for mode,size in (("RGBA",(400,300)),("RGB",(401,300)),("RGB",(4,3))):
                updated=write(mode,size)
                with self.assertRaises(ValueError):
                    authored_spread(source,updated,"70","105")
                self.assertFalse(target.exists())
            marker=Image.Exif()
            marker[274]=6
            rotated=write("RGB",(400,300),exif=marker)
            with self.assertRaises(ValueError):
                authored_spread(source,rotated,"70","105")
