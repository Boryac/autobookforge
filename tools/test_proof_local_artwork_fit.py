import json
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from PIL import Image


class LocalArtworkFitTest(unittest.TestCase):
    def test_full_frame_png_proof_and_exact_pins_before_output(self):
        import proof_local_artwork_fit as tool

        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            root = d / "project"
            media = root / "assets" / "premium-open-art"
            media.mkdir(parents=True)
            art = media / "art.jpg"
            with Image.new("RGB", (600, 900), "white") as image:
                image.paste((23, 74, 49), (0, 0, 600, 55))
                image.paste((151, 66, 41), (0, 845, 600, 900))
                image.save(art, quality=98)
            provenance = media / "evidence.json"
            provenance.write_text('{"source": "synthetic only"}', encoding="utf8")
            sha = lambda path: sha256(path.read_bytes()).hexdigest()
            row = dict(id="fixture", title="Fixture", source_notice="Synthetic provenance only", role="illustration_reference_only",
                       item_url="https://example.invalid", credit="Synthetic", asset=dict(path="premium-open-art/art.jpg",
                           sha256=sha(art), bytes=art.stat().st_size, pixels=[600, 900]),
                       provenance=dict(path="premium-open-art/evidence.json", sha256=sha(provenance)))
            catalog = d / "catalog.json"
            catalog.write_text(json.dumps(dict(schema="autobookforge.local-open-asset-shortlist.v1", items=[row])),
                               encoding="utf8")
            with patch.object(tool, "CATALOG", catalog):
                before = art.read_bytes()
                result = tool.prepare(root, "fixture", d / "proof", width_mm="50.8", height_mm="76.2", target_ppi=300)
                self.assertEqual(result["crop_source_xyxy_exclusive"], [0, 0, 600, 900])
                self.assertEqual([view["fit_pixels"] for view in result["screen_views"]], [[216, 324], [280, 420], [320, 480]])
                self.assertEqual(result["print_estimate"]["effective_ppi"], "300.00")
                self.assertEqual(result["manual_use"], "NOT-ASSESSED")
                self.assertFalse(result["publication_approved"])
                self.assertEqual(result["source_sha256"], row["asset"]["sha256"])
                self.assertEqual(result["proof_sha256"], sha(d / "proof" / "fit-proof.png"))
                with Image.open(d / "proof" / "fit-proof.png") as proof:
                    x, y, w, h = result["screen_views"][0]["proof_rect_xywh"]
                    self.assertGreater(proof.getpixel((x + w//2, y + 6))[1], 50)
                    self.assertGreater(proof.getpixel((x + w//2, y + h - 8))[0], 100)
                self.assertEqual(art.read_bytes(), before)
                with self.assertRaises(FileExistsError):
                    tool.prepare(root, "fixture", d / "proof")
                provenance.write_bytes(b"altered")
                with self.assertRaisesRegex(ValueError, "provenance"):
                    tool.prepare(root, "fixture", d / "new")
                self.assertFalse((d / "new").exists())
