import hashlib
import unittest
from xml.etree.ElementTree import fromstring
from check_epub_credit_receipt import inspect

SOURCE="https://museum.example/item"
LICENSE="https://museum.example/license"
BODY='<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body><img src="plate.jpg"/><img src="plate.jpg"/><section epub:type="credits">%s</section></body></html>'


class SyntheticBook:
    files={"book.opf","body.xhtml","plate.jpg"}
    def __init__(self,credit,raster=b"image A"):
        self.payload=raster
        self.nodes={"META-INF/container.xml":fromstring('<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf"/></rootfiles></container>'),
                    "book.opf":fromstring('<package xmlns="http://www.idpf.org/2007/opf"><manifest><item id="b" href="body.xhtml" media-type="application/xhtml+xml"/><item id="img" href="plate.jpg" media-type="image/jpeg"/></manifest><spine><itemref idref="b"/></spine></package>'),
                    "body.xhtml":fromstring(BODY%credit)}
    def xml(self,name): return self.nodes[name]
    def read(self,name):
        assert name=="plate.jpg"
        return self.payload


class ReceiptTests(unittest.TestCase):
    def test_paired_credit_repeated_image_positive_and_independent_negatives(self):
        a,b=f'<a href="{SOURCE}"/>',f'<a href="{LICENSE}"/>'
        good=f'<p>{a}{b}</p>'
        sha=hashlib.sha256(b"image A").hexdigest()
        check=lambda credit,raster=b"image A":inspect(SyntheticBook(credit,raster),sha,SOURCE,LICENSE,2)
        self.assertTrue(check(good)["passed"])
        self.assertEqual(check(f'<p>{a}</p><p>{b}</p>')["same_record_exact_link_pair_count"],0)
        self.assertFalse(check(good+good)["passed"])
        self.assertEqual(check(good,b"image B")["matched_raster_reference_count"],0)
