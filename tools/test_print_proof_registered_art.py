from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

try:
    import pymupdf
    from PIL import Image
except ImportError:
    pymupdf = None

from print_proof_registered_art import image_rect, registered_art, verify_image


@unittest.skipUnless(pymupdf is not None, "PyMuPDF and Pillow required")
class RegisteredProofArtTest(unittest.TestCase):
    def test_exact_pixels_and_real_pdf_placement(self):
        with TemporaryDirectory() as directory:
            path = Path(directory)
            image = path/"asset.png"
            evidence = path/"note.txt"
            reg = path/"registry.json"
            bitmap = Image.new("RGB",(580,370),(18,99,176))
            bitmap.putpixel((10,40),(75,113,201))
            bitmap.save(image)
            evidence.write_text("Synthetic artwork test only",encoding="utf-8")
            entry = {"png":image.name,"png_sha256":sha256(image.read_bytes()).hexdigest(),
                     "evidence":evidence.name,"evidence_sha256":sha256(evidence.read_bytes()).hexdigest(),
                     "source_label":"Fixture source","credit":"Fixture credit","human_use_scope":"proof only"}
            reg.write_text(json.dumps({"schema":"autobookforge.local-assets.v1","assets":{"selected":entry}}),
                           encoding="utf-8")
            with self.assertRaises(ValueError):
                registered_art(reg,"selected","release","Caption")
            info,pixels = registered_art(reg,"selected","proof only","Caption")
            self.assertEqual(pixels, bitmap.tobytes())
            self.assertEqual(info["credit"],"Fixture credit")
            rect=image_rect(info,285,420,30,8,80,12)
            self.assertAlmostEqual(rect[2]-rect[0],580*72/300)
            self.assertGreater(rect[1],88)
            self.assertLess(rect[3],398)
            with pymupdf.open() as draft:
                page=draft.new_page(width=301,height=436)
                page.insert_image(pymupdf.Rect(rect),pixmap=pymupdf.Pixmap(pymupdf.csRGB,580,370,pixels,0))
                data=draft.tobytes()
            with pymupdf.open(stream=data,filetype="pdf") as reopened:
                verify_image(pymupdf,reopened,reopened[0],info,rect)
                with self.assertRaises(ValueError):
                    verify_image(pymupdf,reopened,reopened[0],info,(0,0,1,1))
            evidence.write_text("Changed",encoding="utf-8")
            with self.assertRaises(ValueError):
                registered_art(reg,"selected","proof only","Caption")
