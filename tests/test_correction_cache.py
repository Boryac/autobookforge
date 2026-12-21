"""Bound the correction cache's disk reads without modifying old entries."""

import io
import json
import unittest
from pathlib import Path
from unittest import mock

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

if __name__ == "__main__":
    unittest.main()
