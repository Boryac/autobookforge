from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

try:
    import pymupdf
except ImportError:
    pymupdf = None

from check_pdf_print_geometry import inspect_pdf, main


@unittest.skipUnless(pymupdf is not None, "PyMuPDF runtime not installed")
class PdfGeometryTest(unittest.TestCase):
    def test_actual_pdf_match_missing_mismatch_stale_and_rotation(self):
        with TemporaryDirectory() as directory:
            path = Path(directory) / "proof.pdf"

            def chosen(*, trim=True, rotate=False, width=425, left=20):
                with pymupdf.open() as doc:
                    page = doc.new_page(width=460, height=660)
                    page.insert_text((40, 40), "Synthetic print proof")
                    xref = page.xref
                    doc.xref_set_key(xref, "CropBox", "[0 0 460 660]")
                    doc.xref_set_key(xref, "BleedBox", "[10 10 440 640]")
                    if trim:
                        doc.xref_set_key(xref, "TrimBox", f"[{left} 20 {width} 620]")
                    if rotate:
                        page.set_rotation(90)
                    path.write_bytes(doc.tobytes())
                return sha256(path.read_bytes()).hexdigest()

            def check(sha):
                return inspect_pdf(path, sha, "142.875", "211.667", "3")

            receipt = chosen()
            result = check(receipt)
            self.assertEqual((result["status"], result["page_count"]), ("match", 1))
            self.assertFalse(result["print_certified"])
            self.assertEqual(result["pages"][0]["boxes"]["TrimBox"]["size_mm"], [142.875, 211.667])
            self.assertEqual(check(chosen(width=420))["pages"][0]["checks"]["trim_size"], False)
            self.assertEqual(check(chosen(left=18))["pages"][0]["checks"]["minimum_bleed"], False)
            missing = check(chosen(trim=False))["pages"][0]
            self.assertEqual(missing["boxes"]["TrimBox"]["state"], "missing_explicit_box")
            self.assertEqual(missing["state"], "boxes_incomplete_or_unsupported")
            self.assertEqual(check(chosen(rotate=True))["pages"][0]["state"], "unsupported_coordinate_space")
            self.assertRaises(ValueError, check, receipt)
            self.assertEqual(main([str(path), "--sha256", receipt, "--trim-width-mm", "142.875",
                                  "--trim-height-mm", "211.667", "--minimum-bleed-mm", "3"]), 2)


    def test_actual_raster_text_overlap_only_on_elected_pages(self):
        with TemporaryDirectory() as directory:
            path = Path(directory) / "proof.pdf"
            with pymupdf.open() as doc:
                for sequence in ("overlap", "near", "invisible", "text_only"):
                    page = doc.new_page(width=460, height=660)
                    doc.xref_set_key(page.xref, "CropBox", "[0 0 460 660]")
                    doc.xref_set_key(page.xref, "BleedBox", "[10 10 440 640]")
                    doc.xref_set_key(page.xref, "TrimBox", "[20 20 425 620]")
                    if sequence != "text_only":
                        pixmap = pymupdf.Pixmap(pymupdf.csRGB, pymupdf.IRect(0, 0, 20, 20), 0)
                        pixmap.clear_with(47)
                        page.insert_image(pymupdf.Rect(40, 40, 180, 180), pixmap=pixmap)
                    page.insert_text((60, 220 if sequence == "near" else 105), "Synthetic content",
                                     render_mode=3 if sequence == "invisible" else 0)
                path.write_bytes(doc.tobytes())
            original = path.read_bytes()
            receipt = sha256(original).hexdigest()

            def check(**extra):
                return inspect_pdf(path, receipt, "142.875", "211.667", "3", **extra)

            self.assertEqual(check()["status"], "match")
            self.assertNotIn("content_overlap", check())
            current = check(overlap_pages=(1, 2, 3, 4))
            self.assertEqual(current["status"], "hold")
            report = current["content_overlap"]
            self.assertEqual([page["status"] for page in report["pages"]],
                             ["possible_overlap", "no_overlap", "no_text_image_pair", "no_text_image_pair"])
            first, = report["pages"][0]["findings"]
            self.assertEqual((first["image_operation"], first["text_operation"]), (1, 2))
            self.assertGreater(min(first["overlap_pt"]), .25)
            self.assertNotIn("Synthetic content", repr(current))
            self.assertEqual(check(overlap_pages=(2,))["status"], "match")
            for invalid in ((), (0,), (1, 1), (5,), (True,)):
                with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                    check(overlap_pages=invalid)
            args = [str(path), "--sha256", receipt, "--trim-width-mm", "142.875",
                    "--trim-height-mm", "211.667", "--minimum-bleed-mm", "3"]
            with patch("builtins.print") as emit:
                self.assertEqual(main(args + ["--check-content-overlap", "1"]), 1)
                self.assertEqual(main(args + ["--check-content-overlap", "2"]), 0)
                self.assertEqual(main(args + ["--check-content-overlap", "9"]), 2)
                self.assertNotIn("Synthetic content", str(emit.call_args_list))
            self.assertEqual(path.read_bytes(), original)


    def test_paint_pair_and_finding_bounds_never_report_clear(self):
        with TemporaryDirectory() as directory:
            path = Path(directory) / "proof.pdf"
            with pymupdf.open() as doc:
                pixmap = pymupdf.Pixmap(pymupdf.csRGB, pymupdf.IRect(0, 0, 12, 12), 0)
                pixmap.clear_with(47)
                for count in (5, 92):
                    page = doc.new_page(width=460, height=660)
                    doc.xref_set_key(page.xref, "CropBox", "[0 0 460 660]")
                    doc.xref_set_key(page.xref, "BleedBox", "[10 10 440 640]")
                    doc.xref_set_key(page.xref, "TrimBox", "[20 20 425 620]")
                    for offset in range(count):
                        page.insert_image(pymupdf.Rect(40 + offset/100, 40, 180, 180), pixmap=pixmap)
                        page.insert_text((60, 105 + offset/100), "Synthetic")
                data = doc.tobytes(garbage=3, deflate=True)
                path.write_bytes(data)
            out = inspect_pdf(path, sha256(data).hexdigest(), "142.875", "211.667", "3", overlap_pages=(1, 2))
            self.assertEqual(out["status"], "hold")
            first, second = out["content_overlap"]["pages"]
            self.assertEqual((first["intersection_count"], len(first["findings"]), first["truncated"]),
                             (25, 16, True))
            self.assertEqual((second["status"], second["findings"]), ("paint_pair_limit", []))


    def test_native_safe_zone_uses_exact_shifted_crop_trim_coordinates(self):
        with TemporaryDirectory() as directory:
            path = Path(directory) / "shifted.pdf"
            with pymupdf.open() as doc:
                for mode in ("safe", "breach", "empty"):
                    page = doc.new_page(width=460, height=660)
                    doc.xref_set_key(page.xref, "CropBox", "[10 15 450 640]")
                    doc.xref_set_key(page.xref, "BleedBox", "[20 25 440 630]")
                    doc.xref_set_key(page.xref, "TrimBox", "[30 35 435 615]")
                    page = doc.reload_page(page)
                    if mode != "empty":
                        pixmap = pymupdf.Pixmap(pymupdf.csRGB, pymupdf.IRect(0, 0, 20, 20), 0)
                        pixmap.clear_with(70)
                        page.insert_image(pymupdf.Rect(100, 530 if mode == "safe" else 562,
                                                      150, 580 if mode == "safe" else 612), pixmap=pixmap)
                        page.insert_text((45 if mode == "safe" else 25, 80), "Synthetic shifted")
                        page.insert_text((1, 15), "Invisible", render_mode=3)
                data = doc.tobytes(garbage=3, deflate=True)
                path.write_bytes(data)
            args = (path, sha256(data).hexdigest(), "142.875", "204.611", "1.7")
            base = inspect_pdf(*args)
            self.assertEqual(base["status"], "match")
            self.assertNotIn("safe_zone", base)
            result = inspect_pdf(*args, safe_pages=(1, 2, 3), safe_margin_mm="5")
            self.assertEqual(result["status"], "hold")
            safe = result["safe_zone"]
            self.assertEqual(safe["margin_mm"], "5")
            one, two, three = safe["pages"]
            self.assertEqual([x["status"] for x in (one, two, three)],
                             ["no_breach", "possible_breach", "no_supported_paint"])
            self.assertEqual([(x["kind"], set(x["outside_pt"])) for x in two["findings"]],
                             [("fill-image", {"bottom"}), ("fill-text", {"left"})])
            self.assertNotIn("Synthetic shifted", repr(result))
            self.assertEqual(inspect_pdf(*args, safe_pages=(1,), safe_margin_mm="5",
                                         overlap_pages=(1,))["status"], "match")
            for kwargs in ({"safe_pages": (1,)}, {"safe_margin_mm": "5"},
                           {"safe_pages": (2,), "safe_margin_mm": "0"},
                           {"safe_pages": (4,), "safe_margin_mm": "5"}):
                with self.subTest(kwargs=kwargs), self.assertRaises(ValueError):
                    inspect_pdf(*args, **kwargs)
            rejected = inspect_pdf(*args, safe_pages=(1,), safe_margin_mm="100")
            self.assertEqual(rejected["safe_zone"]["pages"][0]["status"], "unsupported_safe_area")
            self.assertEqual(path.read_bytes(), data)


    def test_optional_page_boundary_clipping_retains_raw_outer_paint(self):
        """Crop marks must be observed before any intersection discards them."""
        with TemporaryDirectory() as directory:
            path = Path(directory) / "boundary-proof.pdf"
            with pymupdf.open() as doc:
                for crossed in (True, False):
                    page = doc.new_page(width=460, height=660)
                    # Plot in the unshifted MediaBox before electing a smaller CropBox.
                    page.insert_text((85, 80), "Clean reference line")
                    if crossed:
                        stamp = pymupdf.Pixmap(pymupdf.csRGB, pymupdf.IRect(0, 0, 16, 16), 0)
                        stamp.clear_with(90)
                        page.insert_image(pymupdf.Rect(435, 112, 457, 132), pixmap=stamp)
                        page.insert_text((452, 165), "X", fontsize=6)
                    # Ignore a deliberately invisible mark, even outside the crop.
                    page.insert_text((452, 200), "Z", fontsize=6, render_mode=3)
                    doc.xref_set_key(page.xref, "CropBox", "[10 15 450 640]")
                    doc.xref_set_key(page.xref, "BleedBox", "[20 25 440 630]")
                    doc.xref_set_key(page.xref, "TrimBox", "[30 35 435 615]")
                original = doc.tobytes(garbage=3, deflate=True)
                path.write_bytes(original)
            self.assertLess(len(original), 16 * 1024)
            # Independently verify the actual parser exposes both kinds of raw paint.
            with pymupdf.open(stream=original, filetype="pdf") as doc:
                crop_right = doc[0].rect.x1
                paint = doc[0].get_bboxlog()
                self.assertTrue(any(kind == "fill-image" and box[0] < crop_right < box[2]
                                    for kind, box in paint))
                self.assertTrue(any(kind == "fill-text" and box[0] > crop_right
                                    for kind, box in paint))
                self.assertTrue(any(kind == "ignore-text" and box[0] > crop_right
                                    for kind, box in doc[1].get_bboxlog()))

            args = (path, sha256(original).hexdigest(), "142.875", "204.611", "1.7")
            base = inspect_pdf(*args)
            self.assertEqual(base["status"], "match")
            self.assertNotIn("page_boundary_clipping", base)

            report = inspect_pdf(*args, clipping_pages=(1, 2))
            self.assertEqual(report["status"], "hold")
            self.assertEqual(report["page_boundary_clipping"]["status"], "hold")
            crossed, clear = report["page_boundary_clipping"]["pages"]
            self.assertEqual((crossed["page"], clear["page"]), (1, 2))
            self.assertEqual(crossed["status"], "possible_page_clipping")
            self.assertEqual(clear["status"], "no_page_clipping")
            self.assertEqual(
                {(r["kind"], r["classification"]) for r in crossed["findings"]},
                {("fill-image", "partially_outside_crop"), ("fill-text", "fully_outside_crop")},
            )
            self.assertEqual(clear["findings"], [])
            self.assertNotIn("Clean reference line", repr(report))
            self.assertFalse(report["print_certified"])
            self.assertEqual(inspect_pdf(*args, clipping_pages=(2,))["status"], "match")
            self.assertEqual(path.read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
