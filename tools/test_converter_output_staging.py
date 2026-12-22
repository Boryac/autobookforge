from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from autobookforge.core import mobi_converter


class ConverterOutputTests(unittest.TestCase):
    def test_failed_child_cannot_overwrite_or_leave_a_partial_derivative(self):
        real_run = subprocess.run
        with TemporaryDirectory() as temp:
            root = Path(temp)
            source = root / "original.epub"
            source.write_bytes(b"synthetic source")
            old = root / "edition.mobi"
            old.write_bytes(b"existing derivative")
            fresh = root / "edition.azw3"
            touched = []

            def worker(cmd, **kwargs):
                stage = Path(cmd[2])
                touched.append(stage)
                script = ("import pathlib,sys; pathlib.Path(sys.argv[1]).write_bytes(b'x' * (2 * 1024 * 1024));"
                          "sys.stderr.write('synthetic failure'); sys.exit(7)")
                result = real_run([sys.executable, "-B", "-c", script, str(stage)], **kwargs)
                self.assertEqual(stage.stat().st_size, 2 * 1024 * 1024)
                return result

            with patch.object(mobi_converter, "find_calibre", return_value="synthetic"), \
                    patch.object(mobi_converter.subprocess, "run", side_effect=worker):
                for final in (old, fresh):
                    result = mobi_converter.convert_to_mobi(str(source), str(final))
                    self.assertFalse(result.success)
                    self.assertIn("synthetic failure", result.message)
            self.assertEqual(old.read_bytes(), b"existing derivative")
            self.assertFalse(fresh.exists())
            self.assertEqual({path.name for path in root.iterdir()}, {source.name, old.name})
            self.assertEqual([stage.suffix for stage in touched], [".mobi", ".azw3"])

    def test_exit_zero_must_create_bytes_and_success_still_publishes_same_path(self):
        with TemporaryDirectory() as temp:
            final = Path(temp) / "book.azw3"
            final.write_bytes(b"prior")
            with patch.object(mobi_converter, "find_calibre", return_value="synthetic"):
                with patch.object(mobi_converter.subprocess, "run", return_value=subprocess.CompletedProcess([], 0)):
                    result = mobi_converter.convert_to_mobi("source.epub", str(final))
                    self.assertFalse(result.success)
                    self.assertEqual(final.read_bytes(), b"prior")

                def good(cmd, **_):
                    Path(cmd[2]).write_bytes(b"new converted bytes")
                    return subprocess.CompletedProcess(cmd, 0)

                with patch.object(mobi_converter.subprocess, "run", side_effect=good):
                    result = mobi_converter.convert_to_mobi("source.epub", str(final))
                    self.assertTrue(result.success)
                    self.assertEqual(result.output, str(final))
                    self.assertEqual(final.read_bytes(), b"new converted bytes")
            self.assertEqual(list(final.parent.iterdir()), [final])

    def test_timeout_drops_reserved_partial_and_preserves_prior_file(self):
        with TemporaryDirectory() as temp:
            final = Path(temp) / "book.mobi"
            final.write_bytes(b"prior")

            def timeout(cmd, **_):
                Path(cmd[2]).write_bytes(b"interrupted output")
                raise subprocess.TimeoutExpired(cmd, 900)

            with patch.object(mobi_converter, "find_calibre", return_value="synthetic"), \
                    patch.object(mobi_converter.subprocess, "run", side_effect=timeout):
                result = mobi_converter.convert_to_mobi("source.epub", str(final))
            self.assertFalse(result.success)
            self.assertEqual(final.read_bytes(), b"prior")
            self.assertEqual(list(final.parent.iterdir()), [final])
