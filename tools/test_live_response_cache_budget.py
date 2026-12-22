import json
from pathlib import Path
from sys import getsizeof
from tempfile import TemporaryDirectory
import unittest

from autobookforge.llm.client import ResultCache


class LiveResponseCacheBudgetTests(unittest.TestCase):
    def test_default_cache_retained_payload_stops_below_synthetic_input(self):
        cache = ResultCache()
        for i in range(12):
            cache.set(str(i), chr(65 + i) * (2 * 1024 * 1024))
        retained = [value for i in range(12) if (value := cache.get(str(i))) is not None]
        self.assertLessEqual(sum(map(getsizeof, retained)), 16 * 1024 * 1024)
        self.assertGreater(len(retained), 0)
        self.assertIsNotNone(cache.get("11"))

    def test_small_count_caps_even_when_default_byte_budget_is_large(self):
        cache = ResultCache(max_entries=2)
        for n in range(5):
            cache.set(str(n), "small")
        self.assertEqual([i for i in range(5) if cache.get(str(i)) is not None], [3, 4])

    def test_budget_unadmitted_snapshot_is_not_truncated_on_flush(self):
        with TemporaryDirectory() as temp:
            path = Path(temp) / "llm.json"
            original = json.dumps({"one": "retained", "two": "retained", "three": "retained"}).encode()
            path.write_bytes(original)
            cache = ResultCache(str(path), max_entries=2)
            self.assertIsNone(cache.get("one"))
            self.assertEqual(cache.get("three"), "retained")
            cache.set("new", "new entry")
            cache.flush()
            self.assertEqual(path.read_bytes(), original)

    def test_one_oversized_response_does_not_replace_warm_entry(self):
        cache = ResultCache()
        cache.set("same", "known good")
        oversized = "x" * (16 * 1024 * 1024)
        cache.set("same", oversized)
        cache.set("other", oversized)
        self.assertEqual(cache.get("same"), "known good")
        self.assertIsNone(cache.get("other"))
