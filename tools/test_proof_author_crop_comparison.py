from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from PIL import Image
from make_chapter_texture import render_texture
from prepare_asset_derivatives import prepare as derivative
from proof_author_crop_comparison import prepare


def fixture(root):
    source=root/"flower.png"
    source.write_bytes(render_texture("violet-bloom-study"))
    spec=root/"crop.json"
    spec.write_text(json.dumps({"schema":"autobookforge.asset-derivatives.v1","assets":[
        {"source":source.name,"source_sha256":sha256(source.read_bytes()).hexdigest(),
         "crop":[335,70,705,430],"resize_width":340,"output":"selected.png"}]}), encoding="utf8")
    derivative(spec,"variant")
    receipt=root/"variant"/"receipt.json"
    return source,receipt,sha256(receipt.read_bytes()).hexdigest()


class AuthorCropProofTest(unittest.TestCase):
    def test_registered_crop_is_identical_and_no_crop_remains_available(self):
        with TemporaryDirectory() as tmp:
            source, receipt, pin=fixture(Path(tmp))
            before=source.read_bytes()
            report=prepare(receipt,pin,"selected.png","proof")
            self.assertTrue(report["replayed_pixels_equal"])
            self.assertTrue(report["replay_png_bytes_equal"])
            self.assertEqual(report["author_crop_xyxy_exclusive"],[335,70,705,430])
            self.assertEqual(report["uncropped_fit_pixels"],[320,199])
            self.assertEqual(report["cropped_fit_pixels"],[226,220])
            self.assertFalse(report["publication_approved"])
            self.assertEqual(source.read_bytes(),before)
            self.assertEqual(sha256((receipt.parent/"proof"/"comparison.png").read_bytes()).hexdigest(),report["proof_sha256"])
            with self.assertRaises(FileExistsError):
                prepare(receipt,pin,"selected.png","proof")
            with self.assertRaisesRegex(ValueError,"receipt SHA"):
                prepare(receipt,"0"*64,"selected.png","forged")
            altered=receipt.parent/"selected.png"
            with Image.open(altered) as original:
                edit=original.copy()
            with edit:
                edit.putpixel((1,1),(255,0,0))
                edit.save(altered)
            spec=json.loads(receipt.read_bytes())
            spec["assets"][0]["derivative_sha256"]=sha256(altered.read_bytes()).hexdigest()
            receipt.write_text(json.dumps(spec),encoding="utf8")
            with self.assertRaisesRegex(ValueError,"replayed crop pixels"):
                prepare(receipt,sha256(receipt.read_bytes()).hexdigest(),"selected.png","forged")
            self.assertFalse((receipt.parent/"forged").exists())
