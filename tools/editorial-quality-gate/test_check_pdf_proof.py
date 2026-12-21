import tempfile
import unittest
from pathlib import Path

import pymupdf
from check_pdf_proof import inspect, PT_PER_MM


class PdfProofTests(unittest.TestCase):
    def test_real_rendered_pages_geometry_sentinels_and_raster(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "synthetic.pdf"
            with pymupdf.open() as doc:
                a = doc.new_page(width=148 * PT_PER_MM, height=210 * PT_PER_MM)
                a.insert_text((50, 70), "FIRST_BODY_PROOF")
                p = pymupdf.Pixmap(pymupdf.csRGB, pymupdf.IRect(0, 0, 8, 8), False)
                p.clear_with(100)
                a.insert_image(pymupdf.Rect(50, 150, 120, 220), pixmap=p)
                b = doc.new_page(width=148 * PT_PER_MM, height=210 * PT_PER_MM)
                b.insert_text((50, 70), "SECOND_NOTE_PROOF")
                doc.save(path)
            good = inspect(path, 148, 210, ["FIRST_BODY_PROOF", "SECOND_NOTE_PROOF"], 1)
            self.assertTrue(good["passed"])
            self.assertEqual(good["sentinel_pages"], [1, 2])
            self.assertEqual(good["geometry"][0]["visible_raster_placements"], 1)
            bad = inspect(path, 150, 210, ["SECOND_NOTE_PROOF", "FIRST_BODY_PROOF"], 2)
            self.assertEqual(bad["failures"], [
                "expected_raster_not_found", "page_size_mismatch", "sentinel_order_mismatch"
            ])

    def test_malformed_rejected(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "invalid.pdf"
            path.write_bytes(b"not PDF")
            with self.assertRaises(ValueError):
                inspect(path, 148, 210)


if __name__ == "__main__":
    unittest.main()
