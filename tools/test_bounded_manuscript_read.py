import codecs
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from autobookforge.core import encoding
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class BoundedManuscriptReadTests(unittest.TestCase):
    def test_actual_oversize_refuses_before_read_and_exact_boundary_exports(self):
        with TemporaryDirectory() as temp:
            p = Path(temp)
            source = p / "manuscript.txt"
            text = "此书原文 🇯🇵 不更改。"
            payload = codecs.BOM_UTF8 + text.encode()
            source.write_bytes(payload)
            pipe = AutoBookPipeline(cache_dir=str(p / "cache"))
            base = dict(title="Size Witness", cover=False, font_embed="none",
                        correct_level=0, use_cache=False, llm=False)
            blocked = p / "blocked"
            real_open = os.fdopen

            class NoRead:
                def __init__(self, raw):
                    self.raw = raw
                def __enter__(self):
                    self.raw.__enter__()
                    return self
                def __exit__(self, *args):
                    return self.raw.__exit__(*args)
                def fileno(self):
                    return self.raw.fileno()
                def read(self, *_):
                    raise AssertionError("already oversized descriptor was read")

            with patch.object(encoding.os, "fdopen", side_effect=lambda *a, **k: NoRead(real_open(*a, **k))),                  patch.object(encoding, "_detect_bytes", side_effect=AssertionError("oversize decoded")):
                result = pipe.run(str(source), PipelineOptions(
                    output_dir=str(blocked), max_source_bytes=len(payload)-1, **base))
            self.assertFalse(result.success)
            self.assertIn(str(len(payload)-1), result.message)
            self.assertFalse(blocked.exists())
            actual = pipe.run(str(source), PipelineOptions(
                output_dir=str(p / "regular"), max_source_bytes=len(payload), **base))
            self.assertTrue(actual.success, actual.message)
            with ZipFile(actual.output_files["epub"]) as book:
                self.assertIn(text.encode(), book.read("EPUB/chap_0000.xhtml"))
            self.assertEqual(source.read_bytes(), payload)
            self.assertEqual(encoding.detect_and_convert(str(source), max_source_bytes=len(payload)),
                             encoding.detect_and_convert(str(source)))
            self.assertEqual(encoding.decode_with_encoding(str(source), "bogus", max_source_bytes=len(payload)),
                             encoding.detect_and_convert(str(source)))

    def test_limit_is_enforced_when_same_real_descriptor_grows_after_stat(self):
        with TemporaryDirectory() as temp:
            source = Path(temp) / "grow.txt"
            source.write_bytes(b"12345678")
            real_fstat, real_fdopen = os.fstat, os.fdopen
            reads = []

            def grow(descriptor):
                info = real_fstat(descriptor)
                with source.open("ab") as output:
                    output.write(b"x"*1024)
                return info

            class Observed:
                def __init__(self, file):
                    self.file = file
                def __enter__(self):
                    self.file.__enter__()
                    return self
                def __exit__(self, *args):
                    return self.file.__exit__(*args)
                def fileno(self):
                    return self.file.fileno()
                def read(self, count):
                    data = self.file.read(count)
                    reads.append((count, len(data)))
                    return data

            with patch.object(encoding.os, "fstat", side_effect=grow), \
                 patch.object(encoding.os, "fdopen", side_effect=lambda *a, **k: Observed(real_fdopen(*a, **k))), \
                 patch.object(encoding, "_detect_bytes", side_effect=AssertionError("growth was decoded")):
                with self.assertRaisesRegex(encoding.EncodingDetectionError, "32"):
                    encoding.detect_and_convert(str(source), max_source_bytes=32)
            self.assertEqual(sum(count for count, _ in reads), 33)
            self.assertEqual(sum(size for _, size in reads), 33)
            self.assertEqual(source.stat().st_size, 1032)

    def test_invalid_limit_is_not_a_silent_unbounded_read(self):
        with TemporaryDirectory() as temp:
            source = Path(temp) / "book.txt"
            source.write_bytes(b"example")
            for limit in (True, 0, -1, 4.0):
                with self.subTest(limit=limit), self.assertRaises(encoding.EncodingDetectionError):
                    encoding.read_bytes(str(source), max_source_bytes=limit)
