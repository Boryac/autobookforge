from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

try:
    import pymupdf
except ImportError:
    pymupdf = None

from check_pdf_visible_folio import inspect_folios, main


@unittest.skipUnless(pymupdf is not None, "PyMuPDF runtime not installed")
class VisibleFolioTest(unittest.TestCase):
    def test_actual_pdf_ignores_metadata_hidden_off_band_and_duplicate_pages(self):
        with TemporaryDirectory() as directory:
            path = Path(directory) / "proof.pdf"
            choices = ([(7, 588, 0, 1), (321, 130, 0, 1)], [(9, 588, 0, 1)],
                       [(9, 588, 0, 1), (9, 592, 0, 1)],
                       [(10, 588, 3, 1), (10, 588, 0, 0)], [(11, 100, 0, 1)],
                       [(12, 602, 0, 1)], [(13, 588, 0, 1)])
            with pymupdf.open() as doc:
                for folios in choices:
                    page = doc.new_page(width=460, height=660)
                    doc.xref_set_key(page.xref, "CropBox", "[10 15 450 640]")
                    doc.xref_set_key(page.xref, "TrimBox", "[30 45 435 615]")
                    page = doc.reload_page(page)
                    for n, y, mode, opacity in folios:
                        page.insert_text((45, y), f"Page {n}", render_mode=mode, fill_opacity=opacity)
                    page.insert_text((45, 80), "Synthetic No Prose In Receipt")
                doc.set_page_labels([{"startpage": 0, "prefix": "", "style": "D", "firstpagenum": 7}])
                data = doc.tobytes()
                path.write_bytes(data)
            receipt = sha256(data).hexdigest()
            check = lambda **options: inspect_folios(path, receipt, **{
                "first_page": 1, "last_page": 7, "first_number": 7, "band_mm": "12", **options,
            })
            report = check()
            self.assertEqual(report["status"], "hold")
            self.assertFalse(report["print_certified"])
            self.assertEqual([row["status"] for row in report["pages"]], [
                "match", "wrong_number", "duplicate", "missing", "out_of_band", "out_of_band", "match",
            ])
            self.assertEqual(report["pages"][1]["observed"], 9)
            self.assertNotIn("Synthetic", repr(report))
            self.assertNotIn("321", repr(report))
            self.assertEqual(check(first_page=7, first_number=13)["status"], "match")
            for invalid in ({"first_page": 0}, {"last_page": 8}, {"band_mm": "0"}, {"first_number": True}):
                with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                    check(**invalid)
            args = [str(path), "--sha256", receipt, "--first-page", "1", "--last-page", "7",
                    "--first-number", "7", "--footer-band-mm", "12"]
            with patch("builtins.print") as emit:
                self.assertEqual(main(args), 1)
                self.assertNotIn("Synthetic", str(emit.call_args))
            self.assertEqual(path.read_bytes(), data)
            with self.assertRaises(ValueError):
                inspect_folios(path, "0" * 64, first_page=1, last_page=1, first_number=7, band_mm="12")
