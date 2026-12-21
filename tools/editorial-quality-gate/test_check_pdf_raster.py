"""Geometry checks include actual PDF image placements and exact hashes."""
import hashlib
from pathlib import Path
import tempfile
import unittest

import pymupdf
from check_pdf_raster import inspect, _placement


RGB = bytes([80, 140, 200])


class PdfRasterInspection(unittest.TestCase):
    def pdf(self, insert=False, crop=False, rotate_page=False):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        path = Path(work.name) / "synthetic.pdf"
        with pymupdf.open() as d:
            page = d.new_page(width=200, height=180)
            if insert:
                pixels = pymupdf.Pixmap(pymupdf.csRGB, 300, 150, RGB * (300 * 150), False)
                xref = page.insert_image((10, 10, 70, 40), pixmap=pixels)
                page.insert_image((10, 50, 110, 100), xref=xref)
                page.insert_image((125, 10, 155, 70), xref=xref, rotate=90)
                if crop:
                    page.set_cropbox(pymupdf.Rect(0, 0, 140, 180))
                if rotate_page:
                    page.set_rotation(90)
            d.save(path)
        return path, hashlib.sha256(path.read_bytes()).hexdigest()

    def test_actual_repeated_and_rotated_placements(self):
        path, sha = self.pdf(insert=True, rotate_page=True)
        result = inspect(path, sha, 300)
        self.assertEqual(result["rotated_pages"], [1])
        self.assertEqual([x["dpi"] for x in result["placements"]], [[360, 360], [216, 216], [360, 360]])
        self.assertEqual(result["holds"], ["below_requested_dpi"])
        self.assertFalse(result["passes_reported_placement_checks"])
        self.assertTrue(inspect(path, sha, 200)["passes_reported_placement_checks"])

    def test_cropped_raster_held_separately(self):
        path, sha = self.pdf(insert=True, crop=True)
        result = inspect(path, sha, 200)
        self.assertEqual(result["holds"], ["page_cropped"])
        self.assertNotIn("dpi", result["placements"][-1])

    def test_no_raster_and_wrong_exact_input(self):
        path, sha = self.pdf()
        self.assertEqual(inspect(path, sha, 300)["holds"], ["no_reported_raster"])
        for bad in ["0" * 64, "not-a-sha"]:
            with self.assertRaises(ValueError):
                inspect(path, bad, 300)
        with self.assertRaises(ValueError):
            inspect(path, sha, float("nan"))

    def test_skew_degenerate_outside_and_mismatched_measurement_hold(self):
        viewport = pymupdf.Rect(0, 0, 100, 100)
        for transform, bbox, state in [
            ((40, 0, 20, 30, 5, 5), (5, 5, 65, 35), "skew_hold"),
            ((0, 0, 20, 30, 5, 5), (5, 5, 25, 35), "unmeasurable"),
            ((30, 0, 0, 20, -50, 5), (-50, 5, -20, 25), "outside_visible_page"),
            ((30, 0, 0, 20, 5, 5), (5, 5, 36, 25), "unmeasurable"),
        ]:
            r = _placement(dict(width=300, height=150, transform=transform, bbox=bbox), viewport, 300)
            self.assertEqual(r["state"], state)
            self.assertNotIn("dpi", r)


if __name__ == "__main__":
    unittest.main()
