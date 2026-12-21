import tempfile
import unittest
from pathlib import Path

from autobookforge.api.artifacts import available_artifact


class WebArtifactAvailabilityTests(unittest.TestCase):
    def test_only_nonempty_regular_artifacts_are_available(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            folder = root / "directory.epub"
            folder.mkdir()
            empty = root / "empty.epub"
            empty.touch()
            ready = root / "book.epub"
            ready.write_bytes(b"held manuscript")

            for path in (None, "", str(root / "missing.epub"), str(folder), str(empty)):
                with self.subTest(path=path):
                    self.assertIsNone(available_artifact(path))
            self.assertEqual(available_artifact(str(ready)), ready)
            self.assertEqual(ready.read_bytes(), b"held manuscript")
            self.assertEqual(set(root.iterdir()), {folder, empty, ready})
