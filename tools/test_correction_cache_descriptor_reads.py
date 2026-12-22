import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from autobookforge.pipeline import cache as module


class CorrectionDescriptorReads(unittest.TestCase):
    def test_real_small_and_oversized_entries_use_descriptor_size_without_modification(self):
        actual_open = Path.open
        with TemporaryDirectory() as temp:
            root = Path(temp)
            valid = b'{"text":"known","corrections":[]}'
            (root / "small.json").write_bytes(valid)
            with (root / "oversized.json").open("wb") as large:
                large.truncate(module.MAX_DISK_ENTRY_BYTES + 2048)
            reads = []

            class Observed:
                def __init__(self, stream):
                    self.stream = stream
                def __enter__(self):
                    self.stream.__enter__()
                    return self
                def __exit__(self, *args):
                    return self.stream.__exit__(*args)
                def fileno(self):
                    return self.stream.fileno()
                def read(self, size):
                    data = self.stream.read(size)
                    reads.append((size, len(data)))
                    return data

            def tracked(path, *args, **kwargs):
                return Observed(actual_open(path, *args, **kwargs))

            cold = module.CorrectionCache(temp)
            with patch.object(Path, "open", tracked):
                hit = cold.get("small")
                self.assertEqual(hit.text, "known")
                self.assertIs(cold.get("small"), hit)
                self.assertEqual(reads, [(len(valid)+1, len(valid)), (1, 0)])
                reads.clear()
                self.assertIsNone(cold.get("oversized"))
                self.assertEqual(reads, [])
            self.assertEqual((root / "small.json").read_bytes(), valid)
            self.assertEqual((root / "oversized.json").stat().st_size, module.MAX_DISK_ENTRY_BYTES + 2048)

    def test_growing_regular_entry_still_reads_no_more_than_cap_plus_one(self):
        actual_open = Path.open
        actual_fstat = os.fstat
        with TemporaryDirectory() as temp:
            root = Path(temp)
            entry = root / "growing.json"
            entry.write_bytes(b'{"text":"before","corrections":[]}')
            amounts = []

            class Measured:
                def __init__(self, raw):
                    self.raw = raw
                def __enter__(self):
                    self.raw.__enter__()
                    return self
                def __exit__(self, *args):
                    return self.raw.__exit__(*args)
                def fileno(self):
                    return self.raw.fileno()
                def read(self, limit):
                    value = self.raw.read(limit)
                    amounts.append(len(value))
                    return value

            def stat_and_grow(fd):
                info = actual_fstat(fd)
                with actual_open(entry, "ab") as stream:
                    stream.write(b"x"*512)
                return info

            with patch.object(module, "MAX_DISK_ENTRY_BYTES", 64), \
                 patch.object(module.os, "fstat", side_effect=stat_and_grow), \
                 patch.object(Path, "open", lambda path, *a, **k: Measured(actual_open(path, *a, **k))):
                result = module.CorrectionCache(temp).get("growing")
            self.assertIsNone(result)
            self.assertEqual(sum(amounts), 65)
