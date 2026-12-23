from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from PIL import Image, ImageDraw, PngImagePlugin

from prepare_asset_contact_sheet import prepare


class ContactSheetTest(unittest.TestCase):
    def test_exact_order_scope_bytes_full_frame_and_exclusive_output(self):
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            evidence = d / "proof.txt"
            evidence.write_bytes(b"Synthetic permission record; not legal approval.")
            entries = {}
            for key, size, filename in (
                ("tall", (240, 420), "W" * 70 + ".png"),
                ("little", (90, 60), "smaller.png"),
            ):
                path = d / filename
                with Image.new("RGBA", size) as im:
                    draw = ImageDraw.Draw(im)
                    draw.rectangle((0, 0, size[0] - 1, size[1] // 4), fill=(203, 40, 34, 255))
                    draw.rectangle((0, 3 * size[1] // 4, size[0] - 1, size[1] - 1), fill=(30, 122, 80, 255))
                    im.save(path)
                entries[key] = dict(png=path.name, png_sha256=sha256(path.read_bytes()).hexdigest(),
                                    evidence=evidence.name, evidence_sha256=sha256(evidence.read_bytes()).hexdigest(),
                                    source_label="Synthetic artwork", credit="作者署名甲", human_use_scope="Proof only")
            registry, selection = (d / n for n in ("registry.json", "selection.json"))
            registry.write_text(json.dumps({"schema": "autobookforge.local-assets.v1", "assets": entries}), encoding="utf8")
            picks = [dict(asset_id=key, png_sha256=entries[key]["png_sha256"]) for key in ("little", "tall")]
            def plan(scope="Proof only", assets=picks):
                selection.write_text(json.dumps({"schema": "autobookforge.asset-contact-sheet-selection.v1",
                                                 "scope": scope, "assets": assets}), encoding="utf8")
            dest = d / "output"
            plan("Wrong scope")
            with self.assertRaisesRegex(ValueError, "differs"):
                prepare(registry, selection.name, dest.name)
            plan(assets=[picks[0], {**picks[1], "png_sha256": "0" * 64}])
            with self.assertRaisesRegex(ValueError, "stale selection"):
                prepare(registry, selection.name, dest.name)
            plan()
            original = evidence.read_bytes()
            evidence.write_bytes(original + b"!")
            with self.assertRaisesRegex(ValueError, "evidence digest"):
                prepare(registry, selection.name, dest.name)
            self.assertFalse(dest.exists())
            evidence.write_bytes(original)
            before = {file: file.read_bytes() for file in d.iterdir()}
            real_load = PngImagePlugin.PngImageFile.load
            decodes = []
            def track_decoding(image, *args, **kwargs):
                if image.tile:
                    decodes.append(image.size)
                return real_load(image, *args, **kwargs)
            with patch.object(PngImagePlugin.PngImageFile, "load", track_decoding):
                receipt = prepare(registry, selection.name, dest.name)
            self.assertEqual(decodes, [(90, 60), (240, 420)])
            self.assertEqual([row["asset_id"] for row in receipt["assets"]], ["little", "tall"])
            self.assertEqual(receipt["assets"][1]["credit"], entries["tall"]["credit"])
            self.assertFalse(receipt["publication_approved"])
            self.assertFalse(receipt["color_managed_print_proof"])
            image_path = dest / receipt["sheet"]
            self.assertEqual(sha256(image_path.read_bytes()).hexdigest(), receipt["sheet_sha256"])
            with Image.open(image_path) as sheet:
                self.assertLessEqual(sheet.width * sheet.height, 2_000_000)
                for row, frame in zip(receipt["assets"], ((90, 60), (105, 184)), strict=True):
                    left, top, w, h = row["proof_image_rect_xywh"]
                    self.assertEqual((w, h), frame)
                    self.assertEqual(row["source_crop_xyxy_exclusive"], [0, 0, *row["source_pixels"]])
                    self.assertEqual(sheet.getpixel((left + w // 2, top + 5)), (203, 40, 34))
                    self.assertEqual(sheet.getpixel((left + w // 2, top + h // 2)), (228, 224, 217))
                    self.assertEqual(sheet.getpixel((left + w // 2, top + h - 6)), (30, 122, 80))
            self.assertTrue(all(file.read_bytes() == data for file, data in before.items()))
            self.assertEqual(prepare(registry, selection.name, "second")["sheet_sha256"], receipt["sheet_sha256"])
            with self.assertRaises(FileExistsError):
                prepare(registry, selection.name, dest.name)

            # Pin corrupt bytes as a new input rather than relying on the digest check.
            broken = d / entries["little"]["png"]
            data = bytearray(broken.read_bytes())
            offset = data.index(b"IDAT")
            count = int.from_bytes(data[offset-4:offset], "big")
            data[offset+4+count] ^= 1
            broken.write_bytes(data)
            new_pin = sha256(data).hexdigest()
            entries["little"]["png_sha256"] = new_pin
            registry.write_text(json.dumps({"schema": "autobookforge.local-assets.v1", "assets": entries}), encoding="utf8")
            plan(assets=[{**picks[0], "png_sha256": new_pin}, picks[1]])
            with self.assertRaisesRegex(ValueError, "invalid-png"):
                prepare(registry, selection.name, "corrupt")
            self.assertFalse((d / "corrupt").exists())
