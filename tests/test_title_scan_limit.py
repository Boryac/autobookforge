import unittest

from autobookforge.core.splitter import infer_title


class TitleScanLimitTest(unittest.TestCase):
    def test_inspects_only_first_twelve_lf_lines(self):
        self.assertEqual(infer_title("\n" * 11 + "Title\nIgnored"), "Title")
        self.assertEqual(infer_title("\n" * 12 + "Too late", fallback="fallback"), "fallback")
        self.assertEqual(infer_title("123\n" * 11 + "  Title\r\nEnd"), "Title")

    def test_remainder_is_not_split_copied_or_scanned(self):
        class Source(str):
            def split(self, *args, **kwargs):
                raise AssertionError("title should not split the manuscript")

            def __getitem__(self, key):
                if isinstance(key, slice):
                    assert key.stop is not None and key.stop <= 8
                return super().__getitem__(key)

        self.assertEqual(infer_title(Source("The book\n" + "hidden\n" * 99)), "The book")
