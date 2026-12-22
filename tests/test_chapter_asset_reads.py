"""Regression checks for the shared bounded chapter-asset file reader."""

from io import BytesIO
from types import SimpleNamespace
from unittest import TestCase
from unittest.mock import Mock, patch
import stat

from autobookforge.core.chapter_figure import _read_local_file


class _ReadStream(BytesIO):
    def __init__(self, data):
        super().__init__(data)
        self.requests = []

    def fileno(self):
        return 3

    def read(self, size):
        self.requests.append(size)
        return super().read(size)


class ChapterAssetReadsTest(TestCase):
    def setUp(self):
        self.path = Mock()
        self.path.lstat.return_value = self.info(0)

    @staticmethod
    def info(size, inode=1, attrs=0):
        return SimpleNamespace(st_mode=stat.S_IFREG, st_dev=1, st_ino=inode,
                               st_size=size, st_file_attributes=attrs)

    def read(self, stream, info, limit):
        self.path.open.return_value = stream
        with patch("autobookforge.core.chapter_figure.os.fstat", return_value=info):
            return _read_local_file(self.path, limit)

    def test_small_input_never_requests_the_ceiling(self):
        stream = _ReadStream(b"PNG")
        self.assertEqual(self.read(stream, self.info(3), 8 * 1024**2), b"PNG")
        self.assertEqual(stream.requests, [4])

    def test_growth_to_exact_limit_keeps_all_bytes(self):
        data = b"A" * (64 * 1024 + 12)
        stream = _ReadStream(data)
        self.assertEqual(self.read(stream, self.info(3), len(data)), data)
        self.assertEqual(stream.requests, [4, 64 * 1024, 9, 1])

    def test_growth_past_limit_reads_only_one_extra_byte(self):
        stream = _ReadStream(b"longer than the limit")
        with self.assertRaisesRegex(ValueError, "too large"):
            self.read(stream, self.info(3), 8)
        self.assertEqual(stream.requests, [4, 5])

    def test_descriptor_size_identity_and_reparse_are_checked_before_read(self):
        cases = ((self.info(9), "too large"), (self.info(3, inode=2), "changed"),
                 (self.info(3, attrs=stat.FILE_ATTRIBUTE_REPARSE_POINT), "changed"))
        for info, message in cases:
            with self.subTest(info=info):
                stream = _ReadStream(b"PNG")
                with self.assertRaisesRegex(ValueError, message):
                    self.read(stream, info, 8)
                self.assertEqual(stream.requests, [])
