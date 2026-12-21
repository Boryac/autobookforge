"""Resource bounds for the optional local LLM response cache."""

import io
import json
import stat
import unittest
from types import SimpleNamespace
from unittest import mock

from autobookforge.llm import client


class ResultCacheTests(unittest.TestCase):
    def test_oversized_snapshot_is_not_parsed_or_replaced(self):
        payload = b'{"old": "' + b"x" * 256 + b'"}'
        reader = mock.Mock(wraps=io.BytesIO(payload))
        with mock.patch.object(client, "MAX_RESULT_CACHE_BYTES", 64, create=True), \
             mock.patch.object(client.os.path, "exists", return_value=True), \
             mock.patch.object(client.os, "fstat", side_effect=OSError), \
             mock.patch("builtins.open", mock.mock_open()) as opened:
            opened.return_value.__enter__.return_value = reader
            cache = client.ResultCache("llm_cache.json")
            self.assertIsNone(cache.get("old"))
            reader.read.assert_called_once_with(65)
            cache.set("new", "usable in memory")
            self.assertEqual(cache.get("new"), "usable in memory")
            cache.flush()
            opened.assert_called_once_with("llm_cache.json", "rb")

    def test_known_oversized_regular_snapshot_is_not_read(self):
        info = SimpleNamespace(st_mode=stat.S_IFREG, st_size=65)
        with mock.patch.object(client, "MAX_RESULT_CACHE_BYTES", 64), \
             mock.patch.object(client.os.path, "exists", return_value=True), \
             mock.patch.object(client.os, "fstat", return_value=info) as fstat, \
             mock.patch("builtins.open", mock.mock_open()) as opened:
            cache = client.ResultCache("llm_cache.json")
            self.assertIsNone(cache.get("old"))
            cache.flush()
            reader = opened.return_value.__enter__.return_value
            fstat.assert_called_once_with(reader.fileno.return_value)
            reader.read.assert_not_called()
            opened.assert_called_once_with("llm_cache.json", "rb")

    def test_utf8_snapshot_at_exact_limit_remains_readable(self):
        payload = json.dumps({"key": "\u89c2"}, ensure_ascii=False).encode("utf-8")
        with mock.patch.object(client, "MAX_RESULT_CACHE_BYTES", len(payload), create=True), \
             mock.patch.object(client.os.path, "exists", return_value=True), \
             mock.patch.object(client.os, "fstat", side_effect=OSError), \
             mock.patch("builtins.open", mock.mock_open(read_data=payload)):
            self.assertEqual(client.ResultCache("llm_cache.json").get("key"), "\u89c2")

    def test_oversized_write_leaves_existing_snapshot_untouched(self):
        with mock.patch.object(client, "MAX_RESULT_CACHE_BYTES", 64), \
             mock.patch.object(client.os.path, "exists", return_value=True), \
             mock.patch.object(client.os, "fstat", side_effect=OSError), \
             mock.patch.object(client.os, "makedirs"), \
             mock.patch.object(client.os, "replace") as replace, \
             mock.patch("builtins.open", mock.mock_open(read_data=b'{"old": "retained"}')) as opened:
            cache = client.ResultCache("llm_cache.json")
            cache.set("new", "\u89c2" * 19)
            cache.flush()
            self.assertEqual(cache.get("new"), "\u89c2" * 19)
            opened.assert_called_once_with("llm_cache.json", "rb")
            replace.assert_not_called()

    def test_flush_matches_legacy_utf8_bytes_and_reopens_at_exact_limit(self):
        value = "x" * (16 * 1024 - 1) + '\\"\n\u89c2\U0001f977'
        payload = json.dumps({"key": value}, ensure_ascii=False).encode("utf-8")
        with mock.patch.object(client, "MAX_RESULT_CACHE_BYTES", len(payload)), \
             mock.patch.object(client.os.path, "exists", return_value=False), \
             mock.patch.object(client.os, "makedirs"), \
             mock.patch.object(client.os, "replace") as replace, \
             mock.patch("builtins.open", mock.mock_open()) as opened:
            cache = client.ResultCache("llm_cache.json")
            cache.set("key", value)
            cache.flush()
            opened.return_value.write.assert_called_once_with(payload)
            replace.assert_called_once()
        with mock.patch.object(client, "MAX_RESULT_CACHE_BYTES", len(payload)), \
             mock.patch.object(client.os.path, "exists", return_value=True), \
             mock.patch.object(client.os, "fstat", side_effect=OSError), \
             mock.patch("builtins.open", mock.mock_open(read_data=payload)):
            self.assertEqual(client.ResultCache("llm_cache.json").get("key"), value)
