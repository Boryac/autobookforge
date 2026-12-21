import hashlib
from io import BytesIO
import json
import unittest
from zipfile import ZipFile

from PIL import Image

from check_epub_delivery import assess


class DeliveryTest(unittest.TestCase):
    def test_receipt_requires_checks_on_same_snapshot(self):
        raster = BytesIO()
        Image.new("RGB", (48, 24)).save(raster, format="PNG")
        image, evidence = raster.getvalue(), b"synthetic test only"
        member = "EPUB/images/plate.png"
        declaration = json.dumps({
            "chapter": "EPUB/chapter.xhtml", "asset": member,
            "derivative_sha256": hashlib.sha256(image).hexdigest(),
            "evidence_sha256": hashlib.sha256(evidence).hexdigest(),
            "alt": "Alt", "credit": "Credit", "after_paragraph": "Anchor",
        }).encode()

        def archive(css_href, media_type="image/png"):
            stream = BytesIO()
            with ZipFile(stream, "w") as z:
                z.writestr("META-INF/container.xml",
                           '<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container">'
                           '<rootfiles><rootfile full-path="EPUB/book.opf"/></rootfiles></container>')
                z.writestr("EPUB/book.opf", '<package xmlns="http://www.idpf.org/2007/opf"><manifest>'
                           '<item id="c" href="chapter.xhtml" media-type="application/xhtml+xml"/>'
                           '<item id="s" href="style/main.css" media-type="text/css"/>'
                           f'<item id="r" href="images/plate.png" media-type="{media_type}"/>'
                           '</manifest><spine><itemref idref="c"/></spine></package>')
                z.writestr("EPUB/chapter.xhtml", '<html xmlns="http://www.w3.org/1999/xhtml"><head>'
                           f'<link rel="stylesheet" href="{css_href}"/></head><body><p>Anchor</p>'
                           '<figure><img src="images/plate.png" alt="Alt"/><figcaption>Credit</figcaption>'
                           '</figure></body></html>')
                z.writestr(member, image)
                z.writestr("EPUB/style/main.css", "p {}")
            return stream.getvalue()

        epub = archive("style/main.css")
        out = assess(epub, declaration, evidence)
        self.assertTrue(out["ok"])
        self.assertFalse(out["publication_approved"])
        self.assertEqual(out["receipt"]["epub_sha256"], hashlib.sha256(epub).hexdigest())
        self.assertEqual(out["raster"]["width_px"], 48)
        self.assertEqual(out["stylesheets"]["checked"], 1)

        for label, bad in (
            ("raster", archive("style/main.css", "image/jpeg")),
            ("stylesheet", archive("style/missing.css")),
            ("skipped", archive("https://example.invalid/style.css")),
        ):
            with self.subTest(label=label):
                result = assess(bad, declaration, evidence)
                self.assertFalse(result["ok"])
                self.assertTrue(result["preflight"]["ok"])
                self.assertNotIn("receipt", result)
        wrong_evidence = assess(epub, declaration, b"changed")
        self.assertNotIn("receipt", wrong_evidence)
        self.assertFalse(wrong_evidence["preflight"]["ok"])
