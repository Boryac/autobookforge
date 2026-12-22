import unittest
from unittest.mock import patch

from autobookforge.core import boilerplate as bp


class WatermarkContextLimitTest(unittest.TestCase):
    def test_link_without_ad_context_is_preserved_regardless_of_length_or_script(self):
        cfg = bp.AdConfig()
        for prefix in ("", "山"*10 + " ", "山"*11 + " ", "Project: ", "电子邮箱：name@"):
            for url in ("https://example.com", "http://x.a", "example.com"):
                line = prefix + url
                self.assertFalse(bp.looks_like_watermark(line,cfg))
                self.assertEqual(bp.strip_inline_watermarks(line,cfg),line)

    def test_skips_short_line_matcher_for_large_paragraphs(self):
        line = "山"*10000 + " https://example.com"
        with patch.object(bp,"_is_explicit_promotion",side_effect=AssertionError("oversized prose")):
            self.assertFalse(bp.looks_like_watermark(line,bp.AdConfig()))
