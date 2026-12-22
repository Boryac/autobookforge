import tempfile
import unittest
from contextlib import ExitStack
from pathlib import Path
from unittest import mock

from autobookforge.core import fonts


class FontSubsetCacheFailureTests(unittest.TestCase):
    def test_metadata_errors_fall_back_without_touching_cache_paths(self):
        for metadata in ("importlib.metadata.version", "autobookforge.core.fonts.font_cache_dir"):
            with self.subTest(metadata=metadata), \
                 mock.patch.object(fonts, "_font_source_digest", return_value=b"fingerprint"), \
                 mock.patch.object(fonts, "subset_font", return_value=(True, "")) as subset, \
                 mock.patch(metadata, side_effect=PermissionError("unavailable")):
                self.assertEqual(fonts.cached_subset_font("fiction.ttf", "A", "fiction.woff2"), (True, ""))
                subset.assert_called_once_with("fiction.ttf", "A", "fiction.woff2", flavor="woff2")


class FontSubsetCacheTests(unittest.TestCase):
    def setUp(self):
        resources = ExitStack()
        self.addCleanup(resources.close)
        self.root = Path(resources.enter_context(tempfile.TemporaryDirectory()))
        self.cache = self.root / "cache"
        self.cache.mkdir()
        self.source = self.root / "face.ttf"
        self.source.write_bytes(b"first")
        self.dest = self.root / "book.woff2"
        self.calls = 0
        resources.enter_context(mock.patch.object(fonts, "font_cache_dir", return_value=str(self.cache)))
        resources.enter_context(mock.patch.object(fonts, "subset_font", side_effect=self.subset))

    def subset(self, source, chars, dest, flavor=None):
        self.calls += 1
        Path(dest).write_bytes(Path(source).read_bytes() + chars.encode() + b"z" * 1100)
        return True, ""

    def render(self, chars="A"):
        self.assertEqual(fonts.cached_subset_font(str(self.source), chars, str(self.dest)), (True, ""))
        return self.dest.read_bytes()

    def test_exact_source_hits_but_same_path_changed_bytes_regenerate(self):
        before = self.render()
        self.assertEqual(self.render(), before)
        self.assertEqual(self.calls, 1)
        self.source.write_bytes(b"other")
        after = self.render()
        self.assertNotEqual(after, before)
        self.assertTrue(after.startswith(b"otherA"))
        self.assertEqual(self.render(), after)
        self.assertEqual(self.calls, 2)

    def test_source_over_limit_still_generates_without_persisting(self):
        with mock.patch.object(fonts, "FONT_CACHE_MAX_SOURCE_BYTES", 4, create=True):
            self.assertEqual(self.render(), self.render())
        self.assertEqual(self.calls, 2)
        self.assertEqual(list(self.cache.iterdir()), [])

    def test_full_single_slot_preserves_cache_and_copies_exact_new_outputs(self):
        with mock.patch.object(fonts, "FONT_CACHE_SLOTS", 1, create=True):
            first = self.render("A")
            self.assertNotEqual(self.render("B"), first)
            self.assertNotEqual(self.render("B"), first)
            self.assertEqual(self.render("A"), first)
        self.assertEqual(self.calls, 3)
        self.assertEqual(len(list(self.cache.iterdir())), 1)

    def test_bad_cached_payload_is_regenerated_without_overwrite(self):
        expected = self.render()
        payload = next(self.cache.rglob("*.woff2"))
        payload.write_bytes(b"corrupt")
        self.assertEqual(self.render(), expected)
        self.assertEqual(self.calls, 2)
        self.assertEqual(payload.read_bytes(), b"corrupt")

    def test_oversized_subset_is_delivered_without_cache_write(self):
        with mock.patch.object(fonts, "FONT_CACHE_MAX_ENTRY_BYTES", 1024):
            self.assertTrue(self.render().startswith(b"firstA"))
        self.assertEqual(list(self.cache.iterdir()), [])

    def test_growing_committed_payload_is_a_miss_not_a_verified_prefix(self):
        expected = self.render()
        payload = next(self.cache.rglob("*.woff2"))
        actual_open = Path.open

        def append_after_descriptor_size(fd):
            info = original_fstat(fd)
            if info.st_size == len(expected):
                with actual_open(payload, "ab") as changed:
                    changed.write(b"!")
            return info

        original_fstat = fonts.os.fstat
        with mock.patch.object(fonts.os, "fstat", side_effect=append_after_descriptor_size):
            self.assertEqual(self.render(), expected)
        self.assertEqual(self.calls, 2)
        self.assertEqual(payload.read_bytes(), expected + b"!")
