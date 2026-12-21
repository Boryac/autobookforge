from io import BytesIO
import unittest
from zipfile import ZipFile

from PIL import Image

from check_epub_raster import inspect_raster


class RasterTest(unittest.TestCase):
    def test_declared_type_matches_static_decoded_raster(self):
        picture = BytesIO()
        Image.new("RGB", (48, 24)).save(picture, "PNG")
        data = picture.getvalue()

        def archive(declared_type, blob):
            source = BytesIO()
            with ZipFile(source, "w") as z:
                z.writestr("META-INF/container.xml",
                           '<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container">'
                           '<rootfiles><rootfile full-path="EPUB/book.opf"/></rootfiles></container>')
                z.writestr("EPUB/book.opf", '<package xmlns="http://www.idpf.org/2007/opf">'
                           '<manifest><item id="p" href="images/plate.png" '
                           f'media-type="{declared_type}"/></manifest></package>')
                z.writestr("EPUB/images/plate.png", blob)
            return BytesIO(source.getvalue())

        member = "EPUB/images/plate.png"
        self.assertEqual(inspect_raster(archive("image/png", data), member),
                         {"ok": True, "media_type": "image/png", "width_px": 48, "height_px": 24})
        self.assertFalse(inspect_raster(archive("image/jpeg", data), member)["ok"])
        self.assertFalse(inspect_raster(archive("image/png", data[:24]), member)["ok"])
        self.assertFalse(inspect_raster(archive("image/png", data), "EPUB/images/not-there.png")["ok"])
