import errno
import io
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from autobookforge.api.upload_storage import WEB_SOURCE_LIMIT_BYTES, UploadSourceTooLarge, stage_uploaded_manuscript


class WebUploadStorageTests(unittest.TestCase):
    def test_source_limit_rejects_before_copy_or_disk_admission(self):
        class OversizedSpool(io.BytesIO):
            def seek(self, offset, whence=0):
                if whence == io.SEEK_END:
                    return WEB_SOURCE_LIMIT_BYTES + 1
                return super().seek(offset, whence)

            def read(self, *_args):
                raise AssertionError("over-budget spool must not be copied")

        source = OversizedSpool()
        with tempfile.TemporaryDirectory() as sandbox:
            root = Path(sandbox)
            with patch("autobookforge.api.upload_storage.disk_usage") as free:
                with self.assertRaises(UploadSourceTooLarge):
                    stage_uploaded_manuscript(root, root, "book.txt", source)
                free.assert_not_called()
            self.assertEqual(source.tell(), 0)
            self.assertEqual(list(root.iterdir()), [])

    def test_uploads_with_same_name_keep_separate_inputs_and_output_roots(self):
        with tempfile.TemporaryDirectory() as sandbox:
            root = Path(sandbox)
            uploads = root / "uploads"
            outputs = root / "outputs"
            uploads.mkdir()
            outputs.mkdir()

            first, first_output, first_size = stage_uploaded_manuscript(
                uploads, outputs, "book.txt", io.BytesIO(b"first manuscript")
            )
            second, second_output, second_size = stage_uploaded_manuscript(
                uploads, outputs, "book.txt", io.BytesIO(b"second manuscript")
            )

            self.assertEqual(first.name, second.name)
            self.assertEqual(first.name, "book.txt")
            self.assertNotEqual(first.parent, second.parent)
            self.assertEqual(first.parent.parent, uploads)
            self.assertEqual(second.parent.parent, uploads)
            self.assertEqual(first.read_bytes(), b"first manuscript")
            self.assertEqual(second.read_bytes(), b"second manuscript")
            self.assertEqual(first_size, 16)
            self.assertEqual(second_size, 17)
            self.assertNotEqual(first_output, second_output)
            self.assertEqual(first_output.parent, outputs)
            self.assertEqual(second_output.parent, outputs)

            first_epub = first_output / "same-title.epub"
            second_epub = second_output / "same-title.epub"
            first_epub.write_bytes(b"first deliverable")
            second_epub.write_bytes(b"second deliverable")
            self.assertEqual(first_epub.read_bytes(), b"first deliverable")
            self.assertEqual(second_epub.read_bytes(), b"second deliverable")

    def test_large_manuscript_reads_are_bounded_and_preserve_exact_bytes(self):
        class ShortReads(io.BytesIO):
            def read(self, size=-1):
                if not 0 < size <= 64 * 1024:
                    raise AssertionError(f"unbounded read: {size}")
                return super().read(min(size, 31 * 1024))

        payload = b"\x00\r\n\xe8\xa7\x82\xff" * 60_000
        with tempfile.TemporaryDirectory() as sandbox:
            root = Path(sandbox)
            manuscript, _, size = stage_uploaded_manuscript(root, root, "book.txt", ShortReads(payload))
            self.assertEqual(size, len(payload))
            self.assertEqual(manuscript.read_bytes(), payload)

    def test_insufficient_local_space_keeps_existing_download_and_creates_no_job_paths(self):
        with tempfile.TemporaryDirectory() as sandbox:
            root = Path(sandbox)
            uploads = root / "uploads"
            outputs = root / "outputs"
            uploads.mkdir()
            outputs.mkdir()
            existing_upload = uploads / "job-existing"
            existing_upload.mkdir()
            (existing_upload / "book.txt").write_bytes(b"saved manuscript")
            existing_output = outputs / "job-existing"
            existing_output.mkdir()
            held_download = existing_output / "book.epub"
            held_download.write_bytes(b"held deliverable")

            content = b"new manuscript"
            source = io.BytesIO(b"skip:" + content)
            source.seek(5)
            with patch("autobookforge.api.upload_storage.disk_usage", return_value=SimpleNamespace(free=64 * 1024 + len(content) - 1)):
                with self.assertRaises(OSError) as failure:
                    stage_uploaded_manuscript(uploads, outputs, "book.txt", source)

            self.assertEqual(failure.exception.errno, errno.ENOSPC)
            self.assertEqual(source.tell(), 5)
            self.assertEqual(list(uploads.iterdir()), [existing_upload])
            self.assertEqual(list(outputs.iterdir()), [existing_output])
            self.assertEqual((existing_upload / "book.txt").read_bytes(), b"saved manuscript")
            self.assertEqual(held_download.read_bytes(), b"held deliverable")

            with patch("autobookforge.api.upload_storage.disk_usage", return_value=SimpleNamespace(free=64 * 1024 + len(content))):
                manuscript, output_dir, size = stage_uploaded_manuscript(uploads, outputs, "book.txt", source)
            self.assertEqual(manuscript.read_bytes(), content)
            self.assertEqual(size, len(content))
            self.assertTrue(output_dir.is_dir())
            self.assertEqual(held_download.read_bytes(), b"held deliverable")

    def test_output_volume_preflight_fails_before_touching_upload_volume(self):
        with tempfile.TemporaryDirectory() as sandbox:
            root = Path(sandbox)
            uploads = root / "uploads"
            outputs = root / "outputs"
            uploads.mkdir()
            outputs.mkdir()
            source = io.BytesIO(b"source")

            def free_space(path):
                return SimpleNamespace(free=1024 * 1024 if path == uploads else 64 * 1024 - 1)

            with patch("autobookforge.api.upload_storage.disk_usage", side_effect=free_space), self.assertRaises(OSError) as failure:
                stage_uploaded_manuscript(uploads, outputs, "book.txt", source)

            self.assertEqual(failure.exception.errno, errno.ENOSPC)
            self.assertEqual(source.tell(), 0)
            self.assertEqual(list(uploads.iterdir()), [])
            self.assertEqual(list(outputs.iterdir()), [])
