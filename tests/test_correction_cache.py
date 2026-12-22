"""Bound the correction cache's disk reads without modifying old entries."""

import io
import json
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from threading import Barrier
from unittest import mock

from autobookforge.corrector.engine import CorrectionEngine
from autobookforge.pipeline import cache as cache_module


class CorrectionCacheReadTests(unittest.TestCase):
    def test_oversized_disk_entry_is_a_miss_and_only_reads_limit_plus_one(self):
        sample = b'{"text": "' + b"x" * 80 + b'", "corrections": []}'
        reader = mock.Mock(wraps=io.BytesIO(sample))
        with mock.patch.object(cache_module, "MAX_DISK_ENTRY_BYTES", 32, create=True), \
             mock.patch.object(Path, "mkdir"), mock.patch.object(Path, "exists", return_value=True), \
             mock.patch.object(Path, "open", mock.mock_open()) as opened:
            opened.return_value.__enter__.return_value = reader
            cache = cache_module.CorrectionCache("unused")
            self.assertIsNone(cache.get("existing"))
            reader.read.assert_called_once_with(33)
            self.assertEqual(len(cache._mem), 0)

    def test_ordinary_utf8_entry_at_exact_limit_preserves_result_and_warm_hits(self):
        sample = b'{"text":"\xe8\xa7\x82\xe6\xb5\x8b","corrections":[]}'
        with mock.patch.object(cache_module, "MAX_DISK_ENTRY_BYTES", len(sample), create=True), \
             mock.patch.object(Path, "mkdir"), mock.patch.object(Path, "exists", return_value=True), \
             mock.patch.object(Path, "open", mock.mock_open(read_data=sample)) as opened:
            opened.return_value.__enter__.return_value.fileno.side_effect = OSError("virtual test stream")
            cache = cache_module.CorrectionCache("unused")
            result = cache.get("existing")
            self.assertEqual(result.text, "\u89c2\u6d4b")
            self.assertIs(cache.get("existing"), result)
            opened.assert_called_once()


    def test_oversized_writes_do_not_create_file_warm_or_replace(self):
        with mock.patch.object(cache_module, "MAX_DISK_ENTRY_BYTES", 48), \
             mock.patch.object(Path, "mkdir"), mock.patch.object(Path, "write_text") as old_write, \
             mock.patch.object(Path, "write_bytes") as write:
            cache = cache_module.CorrectionCache("unused")
            old = cache_module.CorrectionResult("prior")
            cache.set("existing", old)
            valid = b'{"text": "prior", "corrections": []}'
            write.assert_called_once_with(valid)
            cache.set("existing", cache_module.CorrectionResult("x" * 100))
            cache.set("new", cache_module.CorrectionResult("\u89c2" * 10))
            write.assert_called_once_with(valid)
            old_write.assert_not_called()
            self.assertIs(cache.get("existing"), old)
            self.assertNotIn("new", cache._mem)

    def test_write_stops_visiting_correction_rows_when_byte_cap_is_reached(self):
        row = mock.Mock()
        row.as_dict.return_value = {"original": "x", "replacement": "y"}
        rows = [row] * 30
        with mock.patch.object(cache_module, "MAX_DISK_ENTRY_BYTES", 96), \
             mock.patch.object(Path, "mkdir"), mock.patch.object(Path, "write_bytes") as write:
            cache = cache_module.CorrectionCache("unused")
            cache.set("many", cache_module.CorrectionResult("x", rows))
            self.assertGreater(row.as_dict.call_count, 0)
            self.assertLess(row.as_dict.call_count, len(rows))
            write.assert_not_called()
            self.assertNotIn("many", cache._mem)

    def test_admitted_multiple_rows_match_legacy_json_bytes(self):
        rows = [
            cache_module.Correction(0, 1, "\u89c2", "x", "rule", "letter", 0.9654321),
            cache_module.Correction(1, 2, "\n", "\t", "rule", "whitespace", 1.0),
        ]
        result = cache_module.CorrectionResult("\u89c2\nx", rows)
        expected = json.dumps({"text": result.text, "corrections": [c.as_dict() for c in rows]},
                              ensure_ascii=False).encode("utf-8")
        with mock.patch.object(cache_module, "MAX_DISK_ENTRY_BYTES", len(expected)), \
             mock.patch.object(Path, "mkdir"), mock.patch.object(Path, "write_bytes") as write:
            cache = cache_module.CorrectionCache("unused")
            cache.set("valid", result)
            write.assert_called_once_with(expected)

class CorrectionCacheAggregateTests(unittest.TestCase):
    def test_shared_slots_cap_disk_writes_allow_readback_and_preserve_legacy(self):
        with tempfile.TemporaryDirectory() as sandbox, \
             mock.patch.object(cache_module, "DISK_SLOT_COUNT", 2, create=True), \
             mock.patch.object(cache_module, "MAX_SLOT_ENTRY_BYTES", 64, create=True):
            root = Path(sandbox)
            legacy_key = cache_module.CorrectionCache.make_key("legacy", 2)
            original = b'{"text": "' + b"l" * 80 + b'", "corrections": []}'
            legacy = root / f"{legacy_key}.json"
            legacy.write_bytes(original)
            keys = [cache_module.CorrectionCache.make_key(str(i), 2) for i in range(8)]
            ready = Barrier(len(keys))

            def persist(key):
                cache = cache_module.CorrectionCache(sandbox)
                ready.wait(timeout=5)
                cache.set(key, cache_module.CorrectionResult(key[:8]))
                return cache.get(key).text

            with ThreadPoolExecutor(len(keys)) as pool:
                self.assertEqual(list(pool.map(persist, keys)), [key[:8] for key in keys])

            entries = sorted(root.rglob("*.json"))
            self.assertEqual(len(entries), 3)
            self.assertEqual(list(root.glob("*.json")), [legacy])
            self.assertLessEqual(sum(entry.stat().st_size for entry in entries if entry != legacy), 128)
            cache = cache_module.CorrectionCache(sandbox)
            self.assertEqual(cache.get(legacy_key).text, "l" * 80)
            self.assertEqual(cache.stats()["disk_entries"], 3)
            for entry in entries:
                self.assertEqual(cache.get(entry.stem).text, json.loads(entry.read_bytes())["text"])
            absent = next(key for key in keys if key not in {entry.stem for entry in entries})
            self.assertIsNone(cache.get(absent))
            cache.set(legacy_key, cache_module.CorrectionResult("new legacy result"))
            self.assertEqual(legacy.read_bytes(), original)
            self.assertEqual(sorted(root.rglob("*.json")), entries)

    def test_huge_input_never_reserves_slot(self):
        with tempfile.TemporaryDirectory() as sandbox:
            cache = cache_module.CorrectionCache(sandbox)
            with mock.patch.object(cache_module, "MAX_SLOT_ENTRY_BYTES", 128, create=True), \
                 mock.patch.object(Path, "mkdir") as mkdir, mock.patch.object(Path, "write_bytes") as write:
                cache.set(cache.make_key("huge", 2), cache_module.CorrectionResult("x" * (1024 * 1024)))
                mkdir.assert_not_called()
                self.assertEqual(write.call_count, 0)
            self.assertEqual(list(Path(sandbox).glob("*")), [])

    def test_fresh_correction_still_runs_when_slot_is_occupied_or_malformed(self):
        with tempfile.TemporaryDirectory() as sandbox, \
             mock.patch.object(cache_module, "DISK_SLOT_COUNT", 1):
            cache = cache_module.CorrectionCache(sandbox)
            engine = CorrectionEngine(level=1, cache=cache)
            source = "still compute"
            key = cache.make_key(source, 1)
            slot = Path(sandbox) / "correction-v2-slot-000"
            slot.mkdir()
            entry = slot / f"{key}.json"
            broken = b'{"text": {}, "corrections": []}'
            entry.write_bytes(broken)
            self.assertEqual(engine.correct(source).text, source)
            self.assertEqual(entry.read_bytes(), broken)


if __name__ == "__main__":
    unittest.main()
