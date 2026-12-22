import json
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from PIL import Image, ImageDraw

from prepare_asset_derivatives import prepare
from prepare_registry_from_receipt import prepare as register
from prepare_registered_figure import prepare as select


def write_json(path, data):
    path.write_text(json.dumps(data), encoding="utf8")


class BatchFitTest(unittest.TestCase):
    def test_preserves_frame_alpha_no_enlargement_and_replays_into_actual_epub(self):
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.core.epub_builder import build_epub
        from autobookforge.core.splitter import BookSplit, Chapter

        with TemporaryDirectory() as scratch:
            folder = Path(scratch)
            original = folder / "selected.png"
            with Image.new("RGBA", (180, 360)) as im:
                draw = ImageDraw.Draw(im)
                draw.rectangle((0, 0, 179, 89), fill=(240, 40, 60, 255))
                draw.rectangle((0, 180, 179, 269), fill=(30, 70, 170, 127))
                draw.rectangle((0, 320, 179, 359), fill=(20, 60, 80, 255))
                im.save(original)
            data = original.read_bytes()
            op = dict(source=original.name, source_sha256=sha256(data).hexdigest(), operation="fit")
            manifest = folder / "operations.json"
            def batch(rows):
                write_json(manifest, {"schema": "autobookforge.asset-derivatives.v1", "assets": rows})
                return prepare(manifest, "derived")
            fit = dict(**op, fit_box=[100, 120], output="small.png")
            no_up = dict(**op, fit_box=[900, 900], output="same.png")
            with self.assertRaisesRegex(ValueError, "fit needs"):
                batch([fit, {**no_up, "fit_box": [900, True]}])
            self.assertFalse((folder / "derived").exists())
            receipt = batch([fit, no_up])
            self.assertEqual(original.read_bytes(), data)
            small, same = receipt["assets"]
            self.assertEqual((small["operation"], small["fit_box"], small["resize"]), ("fit", [100, 120], [60, 120]))
            self.assertNotIn("crop", small)
            self.assertEqual(same["resize"], [180, 360])
            dest = folder / "derived"
            derivative = dest / small["output"]
            with Image.open(derivative) as image:
                self.assertEqual((image.mode, image.size), ("RGBA", (60, 120)))
                self.assertEqual([image.getpixel((30, y))[3] for y in (10, 40, 70, 114)], [255, 0, 127, 255])
            self.assertEqual(sha256(derivative.read_bytes()).hexdigest(), small["derivative_sha256"])
            evidence = b"Human source/use fixture"
            (dest / "evidence.txt").write_bytes(evidence)
            write_json(dest / "selection.json", {"schema": "autobookforge.derivative-registry-selection.v1",
                "assets": [dict(id="plate", derivative=derivative.name, evidence="evidence.txt",
                    evidence_sha256=sha256(evidence).hexdigest(), source_label="Synthetic PNG",
                    credit="Author fixture", human_use_scope="Private demo")]})
            receipt_path = dest / "receipt.json"
            def registration(path):
                return register(path, "selection.json", "registry.json", receipt_sha256=sha256(path.read_bytes()).hexdigest())
            altered = dest / "altered.json"
            write_json(altered, {**receipt, "assets": [{**small, "fit_box": [100, 90]}, same]})
            with self.assertRaisesRegex(ValueError, "replayed"):
                registration(altered)
            self.assertFalse((dest / "registry.json").exists())
            registration(receipt_path)
            select(dest / "registry.json", "plate", "Private demo", 0, anchor="First paragraph.",
                   alt="Colored bands", caption="Bands", output="figure.json")
            book = BookSplit("Fit", [Chapter(0, "Chapter", "First paragraph.\nSecond paragraph.", 2, None, None)])
            epub = folder / "fit.epub"
            build_epub(book, str(epub), inline_figure=load_inline_figure(dest / "figure.json"))
            with ZipFile(epub) as archive:
                self.assertEqual(archive.read("EPUB/images/figure-001.png"), derivative.read_bytes())
                self.assertIn(b"Bands | Author fixture", archive.read("EPUB/chap_0000.xhtml"))
