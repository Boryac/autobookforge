import codecs
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from autobookforge.core.encoding import EncodingDetectionError, decode_bytes_strict
from prepare_utf8_import_candidate import prepare


def digest(raw):
    return sha256(raw).hexdigest()


class StrictUtf8CandidateTest(unittest.TestCase):
    def test_signed_candidate_preserves_authored_feff_crlf_and_decomposition(self):
        with TemporaryDirectory() as scratch:
            base = Path(scratch).resolve()
            original = "\ufeff# 第一章\r\n\r\n正文e\u0301\U00020bb7\uFFFD。\r\n"
            for kind, sign in (("utf-8-sig", codecs.BOM_UTF8), ("utf-32", codecs.BOM_UTF32_LE)):
                with self.subTest(kind=kind):
                    source = base / f"synthetic-{kind}.markdown"
                    raw = (original.encode(kind) if kind == "utf-8-sig"
                           else sign + original.encode("utf-32-le"))
                    source.write_bytes(raw)
                    output = base / f"candidate-{kind}"
                    result = prepare(source, output, digest(raw))
                    candidate = (output / "candidate.md").read_bytes()
                    self.assertEqual(candidate, codecs.BOM_UTF8 + original.encode("utf-8"))
                    self.assertEqual(decode_bytes_strict(candidate).text, original)
                    self.assertTrue(result["source_bom"])
                    self.assertTrue(result["candidate_bom"])
                    self.assertEqual(result["candidate_sha256"], digest(candidate))
                    self.assertEqual(result["source_sha256"], digest(raw))
                    self.assertEqual(json.loads((output / "receipt.json").read_text(encoding="utf-8")), result)
                    self.assertNotIn("第一章", json.dumps(result, ensure_ascii=False))
                    self.assertNotIn(str(source), json.dumps(result, ensure_ascii=False))
                    self.assertEqual(source.read_bytes(), raw)

    def test_big5_explicit_and_stale_or_ambiguous_input_leave_destinations_absent(self):
        with TemporaryDirectory() as scratch:
            base = Path(scratch).resolve()
            source = base / "synthetic.txt"
            original = "臺灣繁體稿\r\n"
            raw = original.encode("big5")
            source.write_bytes(raw)
            for pin, chosen, failure in ((digest(raw), None, EncodingDetectionError),
                                         ("0" * 64, "big5", ValueError),
                                         (digest(raw), "latin-1", ValueError)):
                output = base / "refused"
                with self.assertRaises(failure):
                    prepare(source, output, pin, chosen)
                self.assertFalse(output.exists())
            output = base / "manual"
            result = prepare(source, output, digest(raw), "big5")
            self.assertEqual(result["mode"], "strict_selected")
            self.assertFalse(result["candidate_bom"])
            self.assertEqual((output / "candidate.txt").read_bytes(), original.encode("utf-8"))
            with self.assertRaises(FileExistsError):
                prepare(source, output, digest(raw), "big5")
            self.assertEqual(source.read_bytes(), raw)

    def test_cli_creates_fresh_artifacts_only_after_strict_decode(self):
        with TemporaryDirectory() as scratch:
            base = Path(scratch).resolve()
            source = base / "accepted.txt"
            output = base / "new-candidate"
            cli = Path(__file__).with_name("prepare_utf8_import_candidate.py")
            for raw, selection, status in (
                (b"\xef\xbb\xbf\xff", [], 1),
                (b"\xef\xbb\xbfabc", ["--encoding", "big5"], 1),
                (b"a\x00b", ["--encoding", "utf-8"], 1),
                ("章節\r\n".encode(), [], 0),
            ):
                source.write_bytes(raw)
                run = subprocess.run(
                    [sys.executable, "-B", str(cli), str(source), str(output), "--sha256", digest(raw), *selection],
                    capture_output=True, timeout=15, check=False,
                )
                self.assertEqual(run.returncode, status, run.stderr)
                self.assertEqual(output.exists(), status == 0)
                if status == 0:
                    receipt = json.loads(run.stdout)
                    self.assertEqual(receipt["state"], "local_preview_not_imported")
                    self.assertEqual((output / "candidate.txt").read_bytes(), raw)
                    self.assertEqual(receipt["candidate_sha256"], digest(raw))
                    self.assertNotIn(str(source), run.stdout.decode())
                self.assertEqual(source.read_bytes(), raw)
