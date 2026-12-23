import json
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from PIL import Image

from check_registered_cover_artwork import inspect_artwork
from prepare_registered_cover_pair import prepare


class RegisteredCoverArtworkAuditTest(unittest.TestCase):
    def test_actual_prepared_cover_reports_source_limited_ppi_and_rejects_stale_pins(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            image = root / "art.png"
            with Image.new("RGB", (480, 240), (30, 82, 71)) as pixels:
                pixels.save(image)
            note = root / "evidence.txt"
            note.write_bytes(b"Own synthetic pixels for local proof")
            pin = lambda file: sha256(file.read_bytes()).hexdigest()
            entry = dict(png=image.name, png_sha256=pin(image), evidence=note.name, evidence_sha256=pin(note),
                         source_label="Synthetic art", credit="Synthetic author", human_use_scope="Local proof")
            registry = root / "registry.json"
            registry.write_text(json.dumps({"schema": "autobookforge.local-assets.v1", "assets": {"art": entry}}),
                                encoding="utf8")
            selection = root / "selection.json"
            selection.write_text(json.dumps(dict(
                schema="autobookforge.registered-cover-pair.v1", asset_id="art", scope=entry["human_use_scope"],
                source_sha256=entry["png_sha256"], evidence_sha256=entry["evidence_sha256"],
                title="Sample", author="Author", panel_crop=[0, 0, 480, 225],
                width_mm="81.28", height_mm="130.048", target_ppi=300,
            )), encoding="utf8")
            prepare(registry, selection.name, "pair", include_gallery_colophon=True)
            receipt = root / "pair" / "receipt.json"
            original = receipt.read_bytes()
            receipt_pin = pin(receipt)

            panel = inspect_artwork(receipt, receipt_pin, "full-width-panel")
            self.assertEqual(panel["overall_cover_ppi"], {"horizontal": "300.00", "vertical": "300.00"})
            self.assertEqual(panel["source_limited_artwork_ppi"], {"horizontal": "150.00", "vertical": "150.00"})
            self.assertEqual(panel["source_sha256"], entry["png_sha256"])
            self.assertEqual(panel["source_crop"], [0, 0, 480, 225])
            self.assertTrue(panel["cropped"])
            self.assertTrue(panel["upscaled"])
            self.assertFalse(panel["meets_declared_artwork_ppi_target"])
            self.assertFalse(panel["publication_approved"])
            self.assertFalse(panel["artwork_geometry_independently_verified"])

            gallery = inspect_artwork(receipt, receipt_pin, "gallery-colophon")
            self.assertEqual(gallery["source_limited_artwork_ppi"], {"horizontal": "300.00", "vertical": "300.00"})
            self.assertFalse(gallery["cropped"])
            self.assertFalse(gallery["upscaled"])
            self.assertTrue(gallery["meets_declared_artwork_ppi_target"])
            self.assertEqual(gallery["candidate_art_rect"], [240, 430, 480, 240])
            self.assertEqual((receipt.parent / "gallery-colophon.png").read_bytes()[:8], b"\x89PNG\r\n\x1a\n")
            self.assertEqual(receipt.read_bytes(), original)

            with self.assertRaisesRegex(ValueError, "receipt digest"):
                inspect_artwork(receipt, "0" * 64, "gallery-colophon")
            changed = json.loads(original)
            changed["candidates"][2]["art_rect"] = [240, 430, 721, 240]
            receipt.write_text(json.dumps(changed), encoding="utf8")
            with self.assertRaisesRegex(ValueError, "artwork geometry"):
                inspect_artwork(receipt, pin(receipt), "gallery-colophon")
            receipt.write_bytes(original)
            cover = receipt.parent / "gallery-colophon.png"
            cover.write_bytes(cover.read_bytes() + b"!")
            with self.assertRaisesRegex(ValueError, "digest differs"):
                inspect_artwork(receipt, receipt_pin, "gallery-colophon")
