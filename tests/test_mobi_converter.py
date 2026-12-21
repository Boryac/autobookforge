import unittest
from unittest.mock import patch

from autobookforge.core import mobi_converter


class ConvertFormatsTests(unittest.TestCase):
    def test_duplicate_normalized_formats_dispatch_only_once_in_requested_order(self):
        with patch.object(mobi_converter, "find_calibre", return_value="synthetic-calibre"), \
             patch.object(mobi_converter.os, "makedirs"), \
             patch.object(mobi_converter.subprocess, "run") as launched:
            launched.return_value.returncode = 0
            results = mobi_converter.convert_formats(
                "synthetic.epub", "unused", "test", ["MOBI", " epub ", " mobi ", "AZW3", "azw3", " PDF ", "pdf"]
            )
        self.assertEqual(list(results), ["mobi", "epub", "azw3", "pdf"])
        self.assertTrue(all(results[fmt].success for fmt in ("mobi", "epub", "azw3")))
        self.assertFalse(results["pdf"].success)
        self.assertEqual(launched.call_count, 2)
        self.assertEqual([call.args[0][2][-5:] for call in launched.call_args_list], [".mobi", ".azw3"])
