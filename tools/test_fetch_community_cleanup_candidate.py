from contextlib import redirect_stdout, redirect_stderr
from hashlib import sha256
from io import BytesIO, StringIO
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import Mock, patch

from fetch_community_cleanup_candidate import (_download, _subprocess_fetch, acquire, endpoint, main)


PAYLOAD = json.dumps([{"id": 401, "name": "Synthetic source row", "pattern": "fictional matcher",
                       "replacement": "replacement", "group": "sample", "isRegex": False, "isEnabled": True,
                       "scopeTitle": False, "scopeContent": True, "order": 42}]).encode()


class Response(BytesIO):
    def __init__(self, payload, status=200, **headers):
        super().__init__(payload)
        self.status, self.headers = status, headers

    def getheader(self, name, default=None):
        return self.headers.get(name, default)


class ManualCommunityFetchTest(unittest.TestCase):
    def test_known_source_paths_only_and_transport_rejects_redirects_without_credentials(self):
        self.assertEqual(endpoint("tickmao", "5cf76ac47d1e9fd315f786f026ca8fc2997ed8b4"),
                         ("raw.githubusercontent.com", "/tickmao/Novel/5cf76ac47d1e9fd315f786f026ca8fc2997ed8b4/rules/legado/purify.json"))
        self.assertEqual(endpoint("aoaostar", "live"),
                         ("legado.aoaostar.com", "/sources/3f067eb2.json"))
        for provider, version in (("https://example.invalid", "live"), ("tickmao", "../main"), ("aoaostar", "master")):
            with self.assertRaises(ValueError):
                endpoint(provider, version)
        connection = Mock()
        connect = Mock(return_value=connection)
        connection.getresponse.return_value = Response(b"", 302, Location="https://elsewhere.invalid/rules.json")
        with self.assertRaisesRegex(ValueError, "unredirected"):
            _download("aoaostar", "live", connect=connect)
        connect.assert_called_once()
        self.assertEqual(connection.request.call_args.args, ("GET", "/sources/3f067eb2.json"))
        headers = connection.request.call_args.kwargs["headers"]
        for key in ("Authorization", "Cookie", "Proxy-Authorization", "Referer"):
            self.assertNotIn(key, headers)
        connection.close.assert_called_once()

    def test_transport_enforces_length_encoding_and_real_worker_timeout_contract(self):
        conn = Mock()
        fake = Mock(return_value=conn)
        for response in (Response(b"abcdef"), Response(b"abc", **{"Content-Length": "6"}),
                         Response(b"abc", **{"Content-Encoding": "gzip"}),
                         Response(b"a", **{"Content-Length": "3"})):
            conn.getresponse.return_value = response
            with (patch("fetch_community_cleanup_candidate.LIMIT", 5), self.assertRaises(ValueError)):
                _download("tickmao", "live", connect=fake)
        conn.getresponse.return_value = Response(b"abc", **{"Content-Length": "3"})
        self.assertEqual(_download("tickmao", "live", connect=fake), b"abc")
        with patch("fetch_community_cleanup_candidate.subprocess.run", side_effect=subprocess.TimeoutExpired([], 8)) as runner:
            with self.assertRaisesRegex(ValueError, "timed out"):
                _subprocess_fetch("aoaostar", "live")
            self.assertEqual(runner.call_args.kwargs["timeout"], 8.0)
            self.assertIn("-I", runner.call_args.args[0])

    def test_pins_are_checked_before_any_fresh_write_and_no_source_rule_becomes_active(self):
        pin = sha256(PAYLOAD).hexdigest()
        transport = Mock(return_value=PAYLOAD)
        _, first = acquire("aoaostar", "live", expected=pin, transport=transport)
        self.assertEqual(first["inventory"]["counts"], {"held-for-provenance": 1})
        self.assertEqual(first["activated"], 0)
        self.assertFalse(first["rights_verified"])
        self.assertNotIn("fictional matcher", str(first))
        receipt = json.dumps(first["version_receipt"]).encode()
        self.assertEqual(acquire("aoaostar", "live", receipt=receipt, transport=transport)[0], PAYLOAD)
        with self.assertRaisesRegex(ValueError, "not bound"):
            acquire("tickmao", "live", receipt=receipt, transport=transport)
        transport.return_value = PAYLOAD + b"\n"
        with self.assertRaisesRegex(ValueError, "changed"):
            acquire("aoaostar", "live", receipt=receipt, transport=transport)

        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "candidate.json"
            argv = ["tool", "aoaostar", str(target), "--sha256", pin]
            with (patch("sys.argv", argv), patch("fetch_community_cleanup_candidate._subprocess_fetch", return_value=b"bad"),
                  redirect_stderr(StringIO()), self.assertRaises(SystemExit)):
                main()
            self.assertFalse(target.exists())
            with (patch("sys.argv", argv), patch("fetch_community_cleanup_candidate._subprocess_fetch", return_value=PAYLOAD),
                  redirect_stdout(StringIO()) as out):
                self.assertEqual(main(), 0)
            self.assertEqual(target.read_bytes(), PAYLOAD)
            self.assertEqual(json.loads(out.getvalue())["version_receipt"]["rules_sha256"], pin)
            with (patch("sys.argv", argv), patch("fetch_community_cleanup_candidate._subprocess_fetch") as fetcher,
                  redirect_stderr(StringIO()), self.assertRaises(SystemExit)):
                main()
            fetcher.assert_not_called()
            self.assertEqual(target.read_bytes(), PAYLOAD)
