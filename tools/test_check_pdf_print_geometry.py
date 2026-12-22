from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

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


if __name__ == "__main__":
    unittest.main()
