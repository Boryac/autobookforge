from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
from unittest import TestCase, mock
import unittest

from validation_storage_budget import check_budget, admit_proof


class ValidationStorageBudgetTest(TestCase):
    def test_exact_size_reserved_for_next_proof_and_no_cleanup(self):
        with TemporaryDirectory() as d:
            root = Path(d)
            (root/"nested").mkdir()
            (root/"nested"/"proof.png").write_bytes(b"x"*12)
            (root/"receipt.json").write_bytes(b"y"*3)
            usage = lambda _: SimpleNamespace(free=50)
            ok = check_budget(root, max_retained=25, min_free=40, planned=10, usage=usage)
            self.assertEqual(ok["observed_logical_bytes"], 15)
            self.assertEqual(ok["holds"], [])
            held = check_budget(root, max_retained=24, min_free=41, planned=10, usage=usage)
            self.assertEqual(len(held["holds"]), 2)
            self.assertEqual((root/"nested"/"proof.png").read_bytes(), b"x"*12)
            incomplete = check_budget(root, max_retained=100, min_free=0, planned=1,
                                      usage=usage, max_entries=1)
            self.assertIn("incomplete_metadata_scan", incomplete["holds"])
            self.assertFalse(incomplete["cleanup_performed"])
            with self.assertRaises(ValueError):
                admit_proof(root, root.parent/"outside"/"new")
            with mock.patch("validation_storage_budget.check_budget", return_value={"holds":["budget"]}):
                with self.assertRaisesRegex(ValueError,"storage hold"):
                    admit_proof(root, root/"nested"/"new")
            self.assertFalse((root/"nested"/"new").exists())
            from prove_epub_chapter_browser import browser_proof
            with mock.patch("prove_epub_chapter_browser.admit_proof", side_effect=ValueError("storage hold")), \
                    mock.patch("prove_epub_chapter_browser.read_bounded", side_effect=AssertionError("must not open EPUB")):
                with self.assertRaisesRegex(ValueError, "storage hold"):
                    browser_proof(root/"x.epub", root/"chrome.exe", 1, root/"new", proof_root=root)


if __name__ == "__main__":
    unittest.main()
