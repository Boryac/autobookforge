from base64 import b64decode
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET

from PIL import Image

from prepare_cover_isbn_placement import place_isbn

# ISBN Manual illustrative ISBN, not an ISBN assigned by this project.
EXAMPLE = "978-0-11-000222-4"
DIGITS = "9780110002224"
SVG = "{http://www.w3.org/2000/svg}"
XLINK = "{http://www.w3.org/1999/xlink}"


class CoverISBNPlacementTest(unittest.TestCase):
    def test_exact_source_vector_modules_white_region_and_no_clobber(self):
        with TemporaryDirectory() as out:
            root=Path(out)
            source=root/"back.png"; output=root/"checked.svg"
            image=Image.new("RGB",(800,1200),(29,57,62))
            image.paste((255,255,255),(320,750,710,1100))
            image.save(source)
            original=source.read_bytes(); digest=sha256(original).hexdigest()
            args=(source,digest,EXAMPLE,"100","150","45","100","5")
            plan=place_isbn(*args)
            self.assertEqual(plan["state"],"preview")
            self.assertEqual(plan["isbn13"],DIGITS)
            self.assertEqual(plan["symbol_mm"],["37.29","25.93"])
            self.assertEqual(plan["quiet_zone_modules"],[11,7])
            self.assertFalse(output.exists())
            with self.assertRaises(ValueError):
                place_isbn(*args,output=output,accept="0"*64)
            self.assertFalse(output.exists())
            receipt=place_isbn(*args,output=output,accept=plan["accept"])
            original_svg=output.read_bytes()
            self.assertEqual(receipt["output_sha256"],sha256(original_svg).hexdigest())
            self.assertFalse(receipt["print_certified"])
            self.assertFalse(receipt["isbn_assignment_verified"])
            rendered=ET.fromstring(original_svg)
            raster=rendered.find(SVG+"image")
            self.assertEqual(b64decode(raster.get(XLINK+"href").split(",",1)[1]),original)
            symbol=rendered.find(f"{SVG}g[@id='ean13-proof']")
            bars=symbol.find(f"{SVG}g[@id='ean13-bars']")
            black=["0"]*113
            for rect in bars.findall(SVG+"rect"):
                self.assertEqual(rect.get("width"),"1")
                black[int(rect.get("x"))]="1"
            self.assertEqual("".join(black[:11]),"0"*11)
            self.assertEqual("".join(black[-7:]),"0"*7)
            expected=("101" "0111011" "0001001" "0100111" "0011001" "0110011" "0001101"
                      "01010" "1110010" "1110010" "1101100" "1101100" "1101100" "1011100" "101")
            self.assertEqual("".join(black[11:-7]),expected)
            self.assertEqual("".join(node.text for node in symbol.findall(SVG+"text")), DIGITS)
            with self.assertRaises(FileExistsError):
                place_isbn(*args,output=output,accept=plan["accept"])
            self.assertEqual(output.read_bytes(),original_svg)
            self.assertEqual(source.read_bytes(),original)

    def test_stale_nonsafe_nonwhite_wrong_aspect_wrong_isbn_and_ismn_hold(self):
        with TemporaryDirectory() as out:
            root=Path(out)
            source=root/"back.png"
            Image.new("RGB",(800,1200),"white").save(source)
            digest=sha256(source.read_bytes()).hexdigest()
            for isbn,w,h,x,y,m in (
                ("9780110002225","100","150","45","100","5"),
                ("9790060115615","100","150","45","100","5"),
                (EXAMPLE,"100","149","45","100","5"),
                (EXAMPLE,"100","150","64","100","5"),
                (EXAMPLE,"100","150","45","120","5"),
                (EXAMPLE,"100","150","2","100","5"),
            ):
                with self.subTest(isbn=isbn,x=x,y=y),self.assertRaises(ValueError):
                    place_isbn(source,digest,isbn,w,h,x,y,m)
            with Image.open(source) as current:
                changed=current.copy()
            changed.putpixel((400,801),(254,254,254))
            changed.save(source)
            with self.assertRaisesRegex(ValueError,"pinned SHA-256"):
                place_isbn(source,digest,EXAMPLE,"100","150","45","100","5")
            with self.assertRaisesRegex(ValueError,"white"):
                place_isbn(source,sha256(source.read_bytes()).hexdigest(),EXAMPLE,"100","150","45","100","5")
