from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from stat import FILE_ATTRIBUTE_REPARSE_POINT, S_IFLNK, S_IFREG
from types import SimpleNamespace
from unittest import TestCase
from unittest.mock import patch

from autobookforge.api.artifact_receipt import ArtifactReceiptError, read_epub_receipt
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class ArtifactReceiptTest(TestCase):
    def test_real_epub_exact_bytes_and_changed_read_rejection(self):
        with TemporaryDirectory() as scratch:
            epub = Path(scratch, 'book.epub')
            build_epub(BookSplit('Receipt', [Chapter(0, 'Chapter', 'Synthetic paragraph.')]), str(epub))
            payload = epub.read_bytes()
            first = read_epub_receipt(epub, 'job')
            self.assertEqual(first, {
                'schema':'autobookforge.epub-byte-receipt.v1','job_id':'job','format':'epub',
                'bytes':len(payload), 'sha256':sha256(payload).hexdigest(),
            })
            with patch('autobookforge.api.artifact_receipt._identity', side_effect=[1, 2]):
                with self.assertRaises(ArtifactReceiptError):
                    read_epub_receipt(epub, 'job')
            patched = bytearray(payload)
            patched[-1] ^= 1
            epub.write_bytes(patched)
            self.assertNotEqual(read_epub_receipt(epub, 'job')['sha256'], first['sha256'])
            with patch('autobookforge.api.artifact_receipt.EPUB_RECEIPT_LIMIT', 1):
                with self.assertRaises(ArtifactReceiptError):
                    read_epub_receipt(epub, 'job')
            with self.assertRaises(OSError):
                read_epub_receipt(Path(scratch, 'missing.epub'), 'job')

    def test_symlink_and_reparse_leaf_fail_before_open(self):
        for info in (SimpleNamespace(st_mode=S_IFLNK), SimpleNamespace(
                st_mode=S_IFREG, st_file_attributes=FILE_ATTRIBUTE_REPARSE_POINT)):
            with self.subTest(info=info), patch.object(Path, 'lstat', return_value=info), patch(
                    'autobookforge.api.artifact_receipt.os.open') as open_file:
                with self.assertRaises(ArtifactReceiptError):
                    read_epub_receipt(Path('unrelated.epub'), 'job')
                open_file.assert_not_called()
