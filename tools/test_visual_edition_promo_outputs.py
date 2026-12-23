"""Exact Pillow producer-to-advisory tests independent of EbookLib."""
from copy import deepcopy
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from PIL import Image

from check_visual_edition_coherence import _check_promo_outputs
from prepare_cover_promos import prepare


class VisualEditionPromoOutputTest(unittest.TestCase):
    def test_actual_story_combinations_pixels_legacy_and_tampered_receipts(self):
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            cover = d / "cover.png"
            with Image.new("RGB", (120, 192), (245, 241, 232)) as source:
                source.paste((165, 148, 111), (19, 15, 31, 28))
                source.save(cover)
            cover_bytes = cover.read_bytes()
            pin = sha256(cover_bytes).hexdigest()
            policy = dict(cover_sha256=pin, promo_matte="#F5F1EA", cover_swatches={
                "paper": {"xy": [0, 0], "hex": "#F5F1E8"}, "rule": {"xy": [20, 16], "hex": "#A5946F"},
            })
            for hero, story in ((False, False), (True, False), (False, True), (True, True)):
                with self.subTest(hero=hero, story=story):
                    folder = d / f"promo-{int(hero)}-{int(story)}"
                    receipt = prepare(cover, folder.name, expected_sha256=pin, scope="local synthetic proof",
                                      hero=hero, story=story)
                    load = lambda name, _: (folder / name).read_bytes()
                    actual = _check_promo_outputs(cover_bytes, receipt, policy, load)
                    self.assertEqual([item["file"] for item in actual], [item["file"] for item in receipt["outputs"]])
                    self.assertEqual([item["sha256"] for item in actual],
                                     [item["sha256"] for item in receipt["outputs"]])
                    if not story:
                        self.assertNotIn("verified_center_crops", actual[-1])
                        continue
                    self.assertEqual(actual[-1]["verified_center_crops"], receipt["outputs"][-1]["verified_center_crops"])
                    self.assertEqual([item["aspect"] for item in actual[-1]["verified_center_crops"]], ["1:1", "4:5"])
                    wrong = deepcopy(receipt)
                    wrong["outputs"][-1]["verified_center_crops"][0]["inset_pixels"] -= 1
                    with self.assertRaisesRegex(ValueError, "center crop"):
                        _check_promo_outputs(cover_bytes, wrong, policy, load)
                    wrong = deepcopy(receipt)
                    wrong["outputs"][-1]["cover_rect_xywh"][0] += 1
                    with self.assertRaisesRegex(ValueError, "fitted cover rectangle"):
                        _check_promo_outputs(cover_bytes, wrong, policy, load)
                    wrong = deepcopy(receipt)
                    wrong["outputs"].reverse()
                    with self.assertRaisesRegex(ValueError, "format"):
                        _check_promo_outputs(cover_bytes, wrong, policy, load)
                    def load_changed(name, limit):
                        data = load(name, limit)
                        return data + b"stale" if name == "promo-story.png" else data
                    with self.assertRaisesRegex(ValueError, "differs from its pinned receipt"):
                        _check_promo_outputs(cover_bytes, receipt, policy, load_changed)
            self.assertEqual(cover.read_bytes(), cover_bytes)
