import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from autobookforge.corrector.ngram import load_lexicon


class LexiconStreamTests(unittest.TestCase):
    def test_streaming_retains_splitlines_semantics_and_filtering(self):
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "lexicon.txt"
            terms = ("\u89c2\u6d4b", "\u6821\u5bf9", "\u6392\u7248", "\u6253\u6837")
            path.write_bytes((f" {terms[0]}\r\n{terms[1]}\u2028{terms[2]}\x0b{terms[3]}\r"
                              f"{terms[0]}\nignored\n\u89c2\n{terms[0]}{terms[1]}\u89c2\n").encode("utf-8"))
            with patch.object(Path, "read_text", side_effect=AssertionError("whole-file read")) as bulk_read:
                self.assertEqual(load_lexicon(str(path)), set(terms))
                bulk_read.assert_not_called()

    def test_bad_utf8_at_end_does_not_expose_partially_loaded_words(self):
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "lexicon.txt"
            path.write_bytes(("\u89c2\u6d4b\n" * 10_000).encode("utf-8") + b"\xff")
            self.assertEqual(load_lexicon(str(path)), set())
