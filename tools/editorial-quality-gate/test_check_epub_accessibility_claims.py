import hashlib
import io
import unittest
from zipfile import ZipFile

from check_epub_accessibility_claims import inspect_snapshot


def fixture(img, declared=True):
    data=io.BytesIO()
    with ZipFile(data,"w") as z:
        z.writestr("mimetype","application/epub+zip")
        z.writestr("META-INF/container.xml",'<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>')
        declaration='<meta property="schema:accessibilityFeature">alternativeText</meta>' if declared else ''
        z.writestr("book.opf",'<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata>'+declaration+'<meta property="dcterms:conformsTo">Synthetic assertion</meta></metadata><manifest><item id="c" href="c.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c"/></spine></package>')
        z.writestr("c.xhtml",'<html xmlns="http://www.w3.org/1999/xhtml"><body>'+img+'</body></html>')
    return data.getvalue()


class DeclarationTests(unittest.TestCase):
    def test_literal_claim_and_no_alt_attribute_reports_objective_signal(self):
        pdf=fixture('<img src="a.png"/>')
        got=inspect_snapshot(pdf,hashlib.sha256(pdf).hexdigest())
        self.assertEqual(got["review_signal"],"declared-alternativeText-with-missing-img-alt-attributes")
        self.assertEqual(got["literal_property_counts"]["dcterms:conformsTo"]["count"],1)
        self.assertNotIn("Synthetic assertion",str(got))
        with self.assertRaisesRegex(ValueError,"digest"):
            inspect_snapshot(pdf,"0"*64)

    def test_empty_alt_separate_from_missing_and_no_claim_not_certification(self):
        for img,claim,field in [('<img alt="" src="a.png"/>',True,"empty_alt_attribute"),
                                ('<img src="a.png"/>',False,"no_alt_attribute")]:
            data=fixture(img,claim)
            got=inspect_snapshot(data,hashlib.sha256(data).hexdigest())
            self.assertIsNone(got["review_signal"])
            self.assertEqual(got["spine_image_inventory"][field],1)
