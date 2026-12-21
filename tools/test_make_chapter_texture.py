from io import BytesIO
import unittest

from PIL import Image

from make_chapter_texture import PRESETS, SIZE, render_texture


def luminance(color):
    vals = [x / 255 for x in color]
    r, g, b = [x / 12.92 if x <= 0.04045 else ((x + .055) / 1.055) ** 2.4 for x in vals]
    return .2126 * r + .7152 * g + .0722 * b


class TextureTest(unittest.TestCase):
    def test_preset_geometry_is_distinct_and_palette_is_subdued(self):
        outputs = []
        for preset in PRESETS:
            with self.subTest(preset=preset):
                data = render_texture(preset)
                self.assertEqual(data, render_texture(preset))
                outputs.append(data)
                with Image.open(BytesIO(data), formats=("PNG",)) as image:
                    self.assertEqual(image.size, SIZE)
                    self.assertEqual(image.mode, "RGB")
                    self.assertFalse(image.is_animated)
                    colors = image.getcolors(maxcolors=12)
                    self.assertGreaterEqual(len(colors), 3)
                    levels = [luminance(color) for _, color in colors]
                    ratio = (max(levels) + .05) / (min(levels) + .05)
                    self.assertGreater(ratio, 1.4)
                    self.assertLess(ratio, 1.8)
        self.assertNotEqual(*outputs)

    def test_unknown_preset_rejected(self):
        with self.assertRaises(ValueError):
            render_texture("unknown")
