from hashlib import sha256
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from PIL import Image
from autobookforge.api.artifact_spine import inspect_epub_spine
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from prepare_epub_print_proof import print_proof
from print_proof_registered_art import centered_plate

try:
    import pymupdf
except ImportError:
    pymupdf = None


def pin(raw):
    return sha256(raw).hexdigest()


class CenteredPlateGeometryTest(unittest.TestCase):
    def test_group_with_caption_below_keeps_exact_ratio_safe_margins_and_resolution(self):
        width, height, margin, bleed = 420, 595, 40, 8
        x, y = 1450, 704
        size, leading, ascender, descender, lines = 12, 18, 1.1, -.25, 3
        bounds, baseline = centered_plate({"pixel_width": x, "pixel_height": y}, width, height, margin, bleed,
                                          size, leading, ascender, descender, lines)
        l, t, r, b = bounds
        caption_bottom = bleed + baseline + (lines - 1) * leading + size * abs(descender)
        self.assertAlmostEqual((r-l)/(b-t), x/y)
        self.assertGreaterEqual(x*72/(r-l), 300)
        self.assertAlmostEqual(l, width + 2*bleed - r)
        self.assertAlmostEqual(t, height + 2*bleed - caption_bottom)
        self.assertGreaterEqual(l, bleed+margin)
        self.assertGreaterEqual(t, bleed+margin)
        self.assertGreater(bleed+baseline-size*ascender, b)


@unittest.skipUnless(pymupdf is not None, "An existing PyMuPDF runtime is required")
class ActualCenteredPlateProofTest(unittest.TestCase):
    def test_explicit_centered_receipt_preserves_native_default_and_actual_pdf_pixel_integrity(self):
        font = Path(os.environ.get("WINDIR", r"C:\Windows")) / "Fonts" / "simhei.ttf"
        if not font.is_file():
            self.skipTest("An explicit local test TTF is required")
        with TemporaryDirectory() as scratch:
            d = Path(scratch)
            epub, selection, registry = (d / name for name in ("book.epub", "selection.json", "registry.json"))
            title, paragraph = "Opening study", "One selected excerpt for a synthetic print proof."
            build_epub(BookSplit("Studio sample", [Chapter(0, title, paragraph), Chapter(1, "Private", "Hidden material.")]),
                       str(epub), title_page=False)
            raw = epub.read_bytes()
            ordinal = next(row["ordinal"] for row in inspect_epub_spine(raw, pin(raw))["spine"] if row["title"] == title)
            selection.write_text(json.dumps({"schema": "autobookforge.epub-public-excerpt-selection.v1",
                 "chapters": [{"ordinal": ordinal, "title": title, "paragraphs": [paragraph]}]}), encoding="utf8")
            path = d / "art.png"
            with Image.new("RGB", (1450, 704), (54, 96, 127)) as image:
                image.putpixel((0, 0), (117, 30, 18))
                image.putpixel((1449, 703), (18, 108, 97))
                image.save(path)
            evidence = d / "source.json"
            evidence.write_bytes(b"Synthetic scoped evidence, not public text")
            registry.write_text(json.dumps({"schema": "autobookforge.local-assets.v1", "assets": {"art": {
                "png": path.name, "png_sha256": pin(path.read_bytes()), "evidence": evidence.name,
                "evidence_sha256": pin(evidence.read_bytes()), "source_label": "Synthetic test", "credit": "Fixture credit",
                "human_use_scope": "local proof only"}}}), encoding="utf8")
            inputs = (epub, selection, pin(raw), font, pin(font.read_bytes()), "148", "210", "14", "3", "4.3")
            art = (registry, "art", "local proof only", "Whole image plate")
            with self.assertRaisesRegex(ValueError, "requires the editorial"):
                print_proof(*inputs, illustration=art, plate_layout="centered")
            with self.assertRaisesRegex(ValueError, "registered illustration"):
                print_proof(*inputs, profile="editorial", plate_layout="centered")
            legacy = print_proof(*inputs, profile="editorial", illustration=art)
            self.assertEqual(legacy, print_proof(*inputs, profile="editorial", illustration=art, plate_layout="caption-above"))
            self.assertNotIn("layout", legacy["illustration"])
            proposed = print_proof(*inputs, profile="editorial", illustration=art, plate_layout="centered")
            self.assertEqual(proposed["illustration"]["layout"], "centered")
            self.assertNotEqual(proposed["accept"], legacy["accept"])
            printed = d / "centered.pdf"
            with self.assertRaisesRegex(ValueError, "settings changed"):
                print_proof(*inputs, profile="editorial", illustration=art, plate_layout="centered",
                            accept=legacy["accept"], output=printed)
            self.assertFalse(printed.exists())
            actual = print_proof(*inputs, profile="editorial", illustration=art, plate_layout="centered",
                                 accept=proposed["accept"], output=printed)
            self.assertFalse(actual["print_certified"])
            self.assertEqual(actual["output_sha256"], pin(printed.read_bytes()))
            with pymupdf.open(printed) as document:
                page = document[actual["illustration"]["page"] - 1]
                art_info, = page.get_image_info()
                self.assertEqual((art_info["width"], art_info["height"]), (1450, 704))
                self.assertAlmostEqual(art_info["bbox"][3], actual["illustration"]["box_pt"][3], places=2)
                self.assertLess(art_info["bbox"][3], min(word[1] for word in page.get_text("words")))
                self.assertIn("Whole image plate", page.get_text())
                self.assertIn("Fixture credit", page.get_text())
                self.assertNotIn("Hidden material", "\n".join(p.get_text() for p in document))
            self.assertEqual(epub.read_bytes(), raw)
