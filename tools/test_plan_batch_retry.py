from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from plan_batch_retry import SCHEMA, plan


BASE = {"format": "epub", "style": "classic", "correct_level": 0,
        "cover": False, "llm": False, "font_embed": "none"}


def row(job_id, state="failed", data=b"authored text"):
    return {"id": job_id, "state": state, "source": job_id + ".txt",
            "source_sha256": sha256(data).hexdigest(), "options": BASE.copy()}


def ledger(*rows):
    return json.dumps({"schema": SCHEMA, "jobs": rows}).encode()


class BatchRetry(unittest.TestCase):
    def test_real_cli_selects_exact_failed_only_without_spawning_or_writing_targets(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            source, retry = root / "source", root / "retry"
            source.mkdir()
            retry.mkdir()
            (source / "exact.txt").write_bytes(b"authored text")
            (source / "stale.txt").write_bytes(b"edited after the original job")
            (retry / "retry-occupied").mkdir()
            (source / "occupied.txt").write_bytes(b"authored text")
            data = ledger(row("exact"), row("stale"), row("done", "succeeded"), row("occupied"), row("unselected"))
            input_file, receipt = root / "ledger.json", root / "receipt.json"
            input_file.write_bytes(data)
            command = [sys.executable, "-B", str(Path(__file__).with_name("plan_batch_retry.py")),
                       str(input_file), str(source), str(retry), "--job", "done", "--job", "exact",
                       "--job", "stale", "--job", "occupied", "--receipt", str(receipt)]
            result = subprocess.run(command, check=True, capture_output=True)
            report = json.loads(result.stdout)
            self.assertEqual(json.loads(receipt.read_bytes()), report)
            self.assertEqual(report["ledger_sha256"], sha256(data).hexdigest())
            self.assertEqual([entry["id"] for entry in report["candidates"]], ["exact"])
            self.assertEqual(report["candidates"][0]["original_options"], BASE)
            self.assertEqual(report["withheld"], [
                {"id": "done", "reason": "not_failed_in_ledger"},
                {"id": "stale", "reason": "source_digest_changed"},
                {"id": "occupied", "reason": "target_already_exists"},
            ])
            self.assertEqual(report["jobs_started"], 0)
            self.assertEqual(list(retry.iterdir()), [retry / "retry-occupied"])
            original = receipt.read_bytes()
            self.assertNotEqual(subprocess.run(command, capture_output=True).returncode, 0)
            self.assertEqual(receipt.read_bytes(), original)

    def test_duplicate_ambiguous_unsafe_or_unknown_rows_are_refused(self):
        path = Path("unused")
        valid = row("exact")
        for manifest, ids in (
            (ledger(valid, valid), ["exact"]),
            (ledger(valid), ["exact", "exact"]),
            (ledger(valid), ["unknown"]),
            (ledger(dict(valid, source="../exact.txt")), ["exact"]),
            (ledger(dict(valid, source="NUL.txt")), ["exact"]),
            (ledger(dict(valid, options=dict(BASE, llm=True))), ["exact"]),
            (ledger(dict(valid, options=dict(BASE, correct_level=False))), ["exact"]),
        ):
            with self.subTest(ids=ids, manifest=manifest), self.assertRaises(ValueError):
                plan(manifest, ids, path, path)

    def test_missing_source_is_withheld(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            report = plan(ledger(row("missing")), ["missing"], root, root)
            self.assertEqual(report["candidates"], [])
            self.assertEqual(report["withheld"], [{"id": "missing", "reason": "source_unavailable_or_out_of_scope"}])
