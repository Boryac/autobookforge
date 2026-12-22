import codecs
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from autobookforge.core import encoding


class EncodingSnapshotTests(unittest.TestCase):
    def test_auto_and_invalid_explicit_encoding_share_one_open_and_same_metadata(self):
        payload = b"A chapter title and ordinary English prose.\n" * 16
        expected = encoding.DecodeResult(payload.decode("utf8"), "utf-8", 1.0, False, "")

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

    def test_strict_utf8_precedes_heuristic_without_repairing_authored_text(self):
        original = "\u539f\u7a3f\uff1a\u7e41\u9ad4\u8207\u81fa\u7063\u3002"
        mojibake = original.encode("utf8").decode("latin1")
        items = [original, mojibake, "\u79b0\U000e0100\u3000\uf900\ufffd"]
        with tempfile.TemporaryDirectory() as scratch, patch.object(encoding, "_HAS_CHARSET_NORMALIZER", True), \
                patch.object(encoding, "_cn_from_bytes", side_effect=AssertionError("heuristic called"), create=True) as probe:
            path = Path(scratch) / "book.txt"
            for authored in items:
                with self.subTest(authored=repr(authored)):
                    path.write_bytes(authored.encode("utf8"))
                    expected = encoding.DecodeResult(authored, "utf-8", 1.0, False, str(path))
                    self.assertEqual(encoding.detect_and_convert(str(path)), expected)
                    self.assertEqual(encoding.detect_and_convert(str(path), strict=True), expected)
            probe.assert_not_called()

    def test_strict_opt_in_refuses_legacy_guess_but_honors_explicit_codec(self):
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "book.txt"
            for name,text in (("gb18030", "\U00020bb7\u8207\u9577\u8857"),("big5","\u81fa\u7063\u7e41\u9ad4")):
                with self.subTest(codec=name):
                    path.write_bytes(text.encode(name))
                    with self.assertRaises(encoding.EncodingDetectionError):
                        encoding.detect_and_convert(str(path), strict=True)
                    self.assertEqual(encoding.decode_with_encoding(str(path), name, strict=True),
                                     encoding.DecodeResult(text,name,1.0,False,str(path)))
                    with self.assertRaises(encoding.EncodingDetectionError):
                        encoding.decode_with_encoding(str(path), "utf-8", strict=True)
                    with self.assertRaises(encoding.EncodingDetectionError):
                        encoding.decode_with_encoding(str(path), "not-a-codec", strict=True)

    def test_auto_strict_rejects_bad_bom_and_nul_but_accepts_bom_legacy_unicode(self):
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "book.txt"
            text = "\u81fa\u7063\U00020bb7"
            for codec in ("utf-8-sig", "utf-16", "utf-32"):
                path.write_bytes(text.encode(codec))
                self.assertEqual(encoding.detect_and_convert(str(path), strict=True),
                                 encoding.DecodeResult(text,codec,1.0,False,str(path)))
            for payload in (codecs.BOM_UTF8 + b"\xff", b"\xff\xff\x00\x81", b"odd\x00text",
                            codecs.BOM_UTF16_LE + "A\x00".encode("utf-16-le"), text.encode("utf-16-le")):
                path.write_bytes(payload)
                with self.assertRaises(encoding.EncodingDetectionError):
                    encoding.detect_and_convert(str(path), strict=True)
            path.write_bytes(b"")
            self.assertEqual(encoding.detect_and_convert(str(path), strict=True),
                             encoding.DecodeResult("", "utf-8", 1.0, False, str(path)))

    def test_bom_consumed_once_in_auto_and_explicit_strict_modes(self):
        original = "\ufeff第一章\r\ne\u0301正文\U00020bb7"
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "book.txt"
            for signed, selected in (("utf-8-sig", "utf-8-sig"), ("utf-16", "utf-16"),
                                     ("utf-32", "utf-32")):
                with self.subTest(codec=signed):
                    path.write_bytes(original.encode(signed))
                    self.assertEqual(encoding.detect_and_convert(str(path)).text, original)
                    self.assertEqual(encoding.detect_and_convert(str(path), strict=True).text, original)
                    self.assertEqual(encoding.decode_with_encoding(str(path), selected, strict=True).text, original)

    def test_strict_explicit_never_treats_a_conflicting_bom_as_legacy_text_or_admits_nul(self):
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "book.txt"
            for raw, codec in (("标题".encode("utf-8-sig"), "latin-1"),
                               (b"A\x00B", "utf-8"),
                               (b"A\x00B\x00", "utf-16")):
                with self.subTest(codec=codec):
                    path.write_bytes(raw)
                    with self.assertRaises(encoding.EncodingDetectionError):
                        encoding.decode_with_encoding(str(path), codec, strict=True)
