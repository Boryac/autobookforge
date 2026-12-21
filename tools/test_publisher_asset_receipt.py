import hashlib
from io import BytesIO
import json
import unittest
from zipfile import ZipFile

from publisher_asset_receipt import make_receipt


class PublisherAssetReceiptTest(unittest.TestCase):
    def test_exact_artifact_binding_does_not_approve_publication(self):
        asset, evidence = b"synthetic derivative", b"synthetic evidence"
        archive = BytesIO()
        with ZipFile(archive, "w") as z:
            z.writestr("EPUB/images/plate.png", asset)
            z.writestr("EPUB/chapter.xhtml",
                       '<html xmlns="http://www.w3.org/1999/xhtml"><body><p>Anchor</p>'
                       '<figure><img src="images/plate.png" alt="Alt"/><figcaption>Credit</figcaption>'
                       '</figure></body></html>')
        declaration = json.dumps({
            "chapter": "EPUB/chapter.xhtml", "asset": "EPUB/images/plate.png",
            "derivative_sha256": hashlib.sha256(asset).hexdigest(),
            "evidence_sha256": hashlib.sha256(evidence).hexdigest(),
            "alt": "Alt", "credit": "Credit", "after_paragraph": "Anchor",
        }).encode()
        inputs = (archive.getvalue(), declaration, evidence)
        good = make_receipt(*inputs)
        self.assertEqual(good, make_receipt(*inputs))
        self.assertTrue(good["ok"])
        self.assertFalse(good["publication_approved"])
        self.assertEqual(good["receipt"]["epub_sha256"], hashlib.sha256(inputs[0]).hexdigest())
        self.assertNotEqual(good["receipt"], make_receipt(inputs[0], declaration + b"\n", evidence)["receipt"])

        with ZipFile(archive, "a") as z:
            z.comment = b"same visible content, different EPUB bytes"
        changed = make_receipt(archive.getvalue(), declaration, evidence)
        self.assertTrue(changed["ok"])
        self.assertNotEqual(good["receipt"]["epub_sha256"], changed["receipt"]["epub_sha256"])

        for bad in (
            make_receipt(inputs[0], declaration, evidence + b"x"),
            make_receipt(inputs[0], b'{"alt":"x","alt":"y"}', evidence),
        ):
            self.assertFalse(bad["ok"])
            self.assertNotIn("receipt", bad)
