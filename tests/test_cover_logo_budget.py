import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from PIL import Image

from autobookforge.cover import design_render, generator


class CoverLogoBudgetTests(unittest.TestCase):
    def test_over_budget_logo_skips_decode_while_exact_budget_logo_is_rendered(self):
        self.check_logo_budget(generator.generate_cover)

    def test_designed_cover_also_applies_logo_budget_before_decode(self):
        self.check_logo_budget(design_render.render_design_cover)

    def check_logo_budget(self, renderer):
        with tempfile.TemporaryDirectory() as sandbox:
            root = Path(sandbox)
            small, large = root / "small.png", root / "large.png"
            Image.new("RGB", (8, 8), "red").save(small)
            Image.new("RGB", (9, 8), "red").save(large)
            opened = []
            original = Image.Image.convert

            def record(image, mode, *args, **kwargs):
                if mode == "RGBA" and image.size in {(8, 8), (9, 8)}:
                    opened.append(image.size)
                return original(image, mode, *args, **kwargs)

            def cover(logo, name):
                outcome = root / name
                renderer("Test", logo_path=str(logo), output_path=str(outcome), width=256, height=400)
                return outcome.read_bytes()

            with patch.object(generator, "MAX_LOGO_PIXELS", 64, create=True), \
                 patch.object(generator, "_add_grain", side_effect=lambda image, **_: image), \
                 patch.object(design_render, "_add_grain", side_effect=lambda image, **_: image), \
                 patch.object(Image.Image, "convert", record):
                no_logo = cover(root / "missing.png", "base.png")
                self.assertNotEqual(cover(small, "with-logo.png"), no_logo)
                self.assertEqual(opened, [(8, 8)])
                over_budget = cover(large, "skipped.png")
                self.assertEqual(opened, [(8, 8)])
                self.assertEqual(over_budget, no_logo)
