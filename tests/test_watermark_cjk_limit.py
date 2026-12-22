import unittest
from unittest.mock import patch

from autobookforge.core import boilerplate as bp


class WatermarkCjkLimitTest(unittest.TestCase):
    def test_boundary_and_existing_short_line_override(self):
        cfg = bp.AdConfig()
        host = " https://example.com"
        self.assertTrue(bp.looks_like_watermark("\u5c71" * 10 + host, cfg))
        self.assertFalse(bp.looks_like_watermark("\u5c71" * 11 + host, cfg))
        self.assertTrue(bp.looks_like_watermark("\u5c71" * 11 + " http://x.a", cfg))

    def test_halts_after_eleventh_counted_character(self):
        class Limited:
            def findall(self, value):
                raise AssertionError("should not materialize all matches")

            def finditer(self, value):
                yield from range(11)
                raise AssertionError("should not request a twelfth match")

        with patch.object(bp, "_CJK_RE", Limited()):
            self.assertFalse(bp.looks_like_watermark("\u5c71" * 80 + " https://example.com", bp.AdConfig()))
