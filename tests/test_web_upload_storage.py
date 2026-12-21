import io
import tempfile
import unittest
from pathlib import Path

from autobookforge.api.upload_storage import stage_uploaded_manuscript


class WebUploadStorageTests(unittest.TestCase):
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
