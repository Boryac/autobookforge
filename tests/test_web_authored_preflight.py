from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from unittest.mock import patch

from autobookforge.api.authored_preflight import (
    AuthoredPreflightInputError, MANUSCRIPT_MAX_BYTES, preflight_authored_manuscript,
)
from autobookforge.core.authored_verse import AuthoredVerse


class WebAuthoredPreflightTest(TestCase):
    def test_real_exact_match_and_stale_never_keep_manuscript_or_epub(self):
        raw = "First original line.\nSecond original line.\n\nAfter the poem."
        verse = AuthoredVerse(0, (("First original line.", "Second original line."),))
        opts = {"formats":["epub"],"title":"Sample","author":"","llm":False,"correct_level":0,
                "indent_mode":"space","page_ornament":"chapter","vertical":False}
        for data, ready in [(raw, True), (raw.replace("Second original", "Wrong"), False)]:
            with TemporaryDirectory() as root:
                with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                           side_effect=lambda **kw: TemporaryDirectory(dir=root, **kw)):
                    result = preflight_authored_manuscript(BytesIO(data.encode()), "sample.txt", opts, verse=verse)
                self.assertIs(result["ready"], ready)
                self.assertEqual(list(Path(root).iterdir()), [])
        for opts2, payload in [(dict(opts,llm=True), b'a'), (opts, b'a' * (MANUSCRIPT_MAX_BYTES + 1))]:
            with self.assertRaises(AuthoredPreflightInputError):
                preflight_authored_manuscript(BytesIO(payload), "sample.txt", opts2, verse=verse)
        for filename in ("../book.txt", "book.txt.", "book.txt ", "NUL.txt", "COM¹.txt", "LPT².txt", "AUX .txt", "odd.zip"):
            with self.subTest(filename=filename), self.assertRaises(AuthoredPreflightInputError):
                preflight_authored_manuscript(BytesIO(b"fixture"), filename, opts, verse=verse)
