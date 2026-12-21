import io
import unittest
from urllib.error import HTTPError
from unittest.mock import patch

from autobookforge.llm import client
from autobookforge.llm.settings import LLMSettings


class WatchedResponse(io.BytesIO):
    def read(self, size=-1):
        self.requested = getattr(self, "requested", []) + [size]
        data = super().read(size)
        self.bytes_read = getattr(self, "bytes_read", 0) + len(data)
        return data


class LLMResponseBudgetTests(unittest.TestCase):
    def setUp(self):
        self.llm = client.LLMClient(LLMSettings(base_url="https://fiction.invalid/v1", api_key="dummy", model="mock"))

    def test_chat_at_byte_limit_accepts_utf8_and_oversized_chat_is_rejected(self):
        json_body = '{"content":"\u89c2"}'.encode("utf-8")
        exact = WatchedResponse(json_body)
        excessive = WatchedResponse(json_body + b" " * 1024)
        with patch.object(client, "MAX_PROVIDER_RESPONSE_BYTES", len(json_body), create=True), \
             patch.object(client.urllib.request, "urlopen", side_effect=(exact, excessive)):
            self.assertEqual(self.llm._post({}), {"content": "\u89c2"})
            with self.assertRaises(client.LLMError) as failed:
                self.llm._post({})
        self.assertEqual(failed.exception.kind, "bad_response")
        self.assertFalse(failed.exception.retryable)
        self.assertEqual(excessive.bytes_read, len(json_body) + 1)
        self.assertTrue(all(0 < n <= 64 * 1024 for n in exact.requested + excessive.requested))

    def test_models_over_budget_uses_existing_chat_fallback(self):
        large = WatchedResponse(b'{"data":[]}' + b" " * 1024)
        fallback = WatchedResponse(b'{"choices":[{"message":{"content":"ok"}}]}')
        with patch.object(client, "MAX_PROVIDER_RESPONSE_BYTES", 64, create=True), \
             patch.object(client.urllib.request, "urlopen", side_effect=(large, fallback)):
            result = self.llm.test_connection()
        self.assertTrue(result["ok"])
        self.assertIn("ok", result["detail"])
        self.assertEqual(large.bytes_read, 65)

    def test_http_error_reads_only_prefix_and_keeps_protocol_classification(self):
        stream = WatchedResponse(b"unknown response_format" + b" " * 1024)
        error = HTTPError("https://fiction.invalid", 400, "failure", {}, stream)
        with patch.object(client, "MAX_PROVIDER_ERROR_BYTES", 64, create=True), \
             patch.object(client.urllib.request, "urlopen", side_effect=error):
            with self.assertRaises(client.LLMError) as failed:
                self.llm._post({})
        self.assertEqual(failed.exception.kind, "json_mode_unsupported")
        self.assertEqual(stream.bytes_read, 64)
