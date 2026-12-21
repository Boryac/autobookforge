import codecs
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from autobookforge.core import encoding


class EncodingSnapshotTests(unittest.TestCase):
    @unittest.skipUnless(encoding._HAS_CHARSET_NORMALIZER, "charset-normalizer unavailable")
    def test_auto_and_invalid_explicit_encoding_share_one_open_and_same_metadata(self):
        from charset_normalizer import from_bytes

        payload = b"A chapter title and ordinary English prose.\n" * 16
        best = from_bytes(payload).best()
        expected = encoding.DecodeResult(
            str(best), best.encoding, max(best.percent_coherence / 100.0, 0.5), False, "",
        )
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "book.txt"
            path.write_bytes(payload)
            expected.path = str(path)
            for decode in (encoding.detect_and_convert, lambda p: encoding.decode_with_encoding(p, "not-a-codec")):
                with self.subTest(decode=decode), patch("builtins.open", wraps=open) as opened:
                    self.assertEqual(decode(str(path)), expected)
                    opened.assert_called_once_with(str(path), "rb")

    def test_bom_and_explicit_legacy_text_use_original_metadata(self):
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "book.txt"
            text = "\u89c2\u6d4b\U0001f977"
            path.write_bytes(codecs.BOM_UTF8 + text.encode("utf-8"))
            self.assertEqual(encoding.detect_and_convert(str(path)), encoding.DecodeResult(text, "utf-8-sig", 1.0, False, str(path)))
            self.assertEqual(encoding.decode_with_encoding(str(path), "utf-8"), encoding.DecodeResult(text, "utf-8", 1.0, False, str(path)))
            path.write_bytes(text.encode("gb18030"))
            self.assertEqual(encoding.decode_with_encoding(str(path), "gb18030"), encoding.DecodeResult(text, "gb18030", 1.0, False, str(path)))

    def test_legacy_fallback_and_failed_decode_keep_same_error_behavior(self):
        with tempfile.TemporaryDirectory() as scratch, patch.object(encoding, "_HAS_CHARSET_NORMALIZER", False):
            path = Path(scratch) / "book.txt"
            text = "\u89c2\u6d4b\U0001f977"
            path.write_bytes(text.encode("gb18030"))
            self.assertEqual(encoding.detect_and_convert(str(path), ("utf-8", "gb18030")), encoding.DecodeResult(text, "gb18030", 0.4, True, str(path)))
            with self.assertRaises(encoding.EncodingDetectionError):
                encoding.detect_and_convert(str(path), ("ascii",))
