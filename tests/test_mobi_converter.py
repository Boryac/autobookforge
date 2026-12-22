import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from autobookforge.core import mobi_converter


class ConvertFormatsTests(unittest.TestCase):
    def test_duplicate_normalized_formats_dispatch_only_once_in_requested_order(self):
        def convert(cmd, **_):
            Path(cmd[2]).write_bytes(b"synthetic converted output")
            return mobi_converter.subprocess.CompletedProcess(cmd, 0)

        with TemporaryDirectory() as out, patch.object(mobi_converter, "find_calibre", return_value="synthetic-calibre"), \
             patch.object(mobi_converter.subprocess, "run", side_effect=convert) as launched:
            results = mobi_converter.convert_formats(
                "synthetic.epub", out, "test", ["MOBI", " epub ", " mobi ", "AZW3", "azw3", " PDF ", "pdf"]
            )
        self.assertEqual(list(results), ["mobi", "epub", "azw3", "pdf"])
        self.assertTrue(all(results[fmt].success for fmt in ("mobi", "epub", "azw3")))
        self.assertFalse(results["pdf"].success)
        self.assertEqual(launched.call_count, 2)
        self.assertEqual([call.args[0][2][-5:] for call in launched.call_args_list], [".mobi", ".azw3"])
