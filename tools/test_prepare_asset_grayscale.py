from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from PIL import Image, ImageDraw, PngImagePlugin

from prepare_asset_derivatives import prepare
from prepare_registered_figure import prepare as select
from prepare_registry_from_receipt import prepare as register


def write(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf8")


def digest(data):
    return sha256(data).hexdigest()


class EInkGrayscaleTest(unittest.TestCase):
    def test_two_real_formats_replay_and_package_without_source_changes(self):
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.core.epub_builder import build_epub
        from autobookforge.core.splitter import BookSplit, Chapter

        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            originals, rows = {}, []
            for mode, name, fill, fit in (("RGB", "opaque.png", (200,80,30), [50,40]),
                                          ("RGBA", "alpha.png", (200,80,30,127), [200,200])):
                source = root / name
                info = PngImagePlugin.PngInfo()
                info.add_text("PrivateDescription", "must not propagate")
                with Image.new(mode, (80,40), fill) as im:
                    ImageDraw.Draw(im).rectangle((40,0,79,39), fill=(5, 40, 210) + ((230,) if mode == "RGBA" else ()))
                    im.save(source, pnginfo=info)
                originals[name] = source.read_bytes()
                rows.append({"source": name, "source_sha256": digest(originals[name]), "operation": "grayscale-fit",
                             "fit_box": fit, "output": "grey-" + name})
            manifest = root / "operations.json"
            def batch(records, out):
                write(manifest, {"schema": "autobookforge.asset-derivatives.v1", "assets": records})
                return prepare(manifest, out)

            with self.assertRaisesRegex(ValueError, "pinned source digest mismatch"):
                batch([rows[0], dict(rows[1],source_sha256="0"*64)], "bad")
            self.assertFalse((root / "bad").exists())
            receipt = batch(rows, "grey")
            self.assertFalse(receipt["publication_approved"])
            selection = []
            dest = root / "grey"
            evidence = b"Synthetic author selections for local e-ink grayscale fixture only."
            (dest / "evidence.txt").write_bytes(evidence)
            for i, (row, record) in enumerate(zip(rows,receipt["assets"],strict=True)):
                self.assertEqual((record["operation"], record["fit_box"]), ("grayscale-fit", row["fit_box"]))
                self.assertEqual(record["source_sha256"], row["source_sha256"])
                self.assertEqual((root / row["source"]).read_bytes(), originals[row["source"]])
                asset = dest / row["output"]
                self.assertEqual(record["derivative_sha256"], digest(asset.read_bytes()))
                mode, size = (("L",(50,25)),("LA",(80,40)))[i]
                with Image.open(asset) as made, Image.open(root / row["source"]) as source:
                    self.assertEqual((made.mode, made.size, made.info), (mode,size,{}))
                    with source.resize(size,Image.Resampling.LANCZOS) as sized:
                        with sized.convert(mode) as independent:
                            self.assertEqual(made.tobytes(), independent.tobytes())
                    if i == 1:
                        self.assertEqual([made.getpixel((x,20))[1] for x in (0,79)],[127,230])
                selection.append(dict(id=f"plate{i}",derivative=asset.name,evidence="evidence.txt",
                    evidence_sha256=digest(evidence),source_label="Synthetic grayscale fixture",
                    credit="Original author fixture",human_use_scope="Private proof"))
            write(dest / "selection.json", {"schema": "autobookforge.derivative-registry-selection.v1", "assets": selection})

            forged = dest / "forged.json"
            write(forged, {**receipt,"assets":[{**receipt["assets"][0],"operation":"fit"},receipt["assets"][1]]})
            with self.assertRaisesRegex(ValueError, "replayed"):
                register(forged, "selection.json", "registry.json", receipt_sha256=digest(forged.read_bytes()))
            self.assertFalse((dest / "registry.json").exists())
            receipt_path = dest / "receipt.json"
            register(receipt_path, "selection.json", "registry.json", receipt_sha256=digest(receipt_path.read_bytes()))
            select(dest / "registry.json", "plate1", "Private proof", 0, anchor="First paragraph.",
                   alt="Two gray bands", caption="Bands", output="figure.json")
            epub = root / "sample.epub"
            chapter = Chapter(0,"Study","First paragraph.\nSecond paragraph.",2,None,None)
            build_epub(BookSplit("E-ink grayscale",[chapter]),str(epub),inline_figure=load_inline_figure(dest / "figure.json"))
            with ZipFile(epub) as actual:
                self.assertEqual(actual.read("EPUB/images/figure-001.png"), (dest / "grey-alpha.png").read_bytes())
                self.assertIn(b"Two gray bands", actual.read("EPUB/chap_0000.xhtml"))
