import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import target_storage_status as meter


class StorageTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="abf-storage-meter-")
        self.addCleanup(self.temp.cleanup)
        checkout = Path(self.temp.name).resolve()
        self.script = checkout / "tools" / "target_storage_status.py"
        self.script.parent.mkdir()
        self.script.write_bytes(Path(meter.__file__).read_bytes())
        self.path = checkout / "target" / "fixture"
        fixture = {
            "debug/deps/test.exe": b"x" * 11, "debug/incremental/one/opaque.bin": b"x" * 23,
            "release/build/external-name": b"x" * 17, "abf-root-check-tmp/proof.epub": b"x" * 37,
            "untracked/never-scanned.exe": b"x" * 73,
        }
        for leaf, contents in fixture.items():
            target = self.path / leaf
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(contents)

    def test_exact_selected_metadata_and_legacy_nonblocking_cli(self):
        process = subprocess.run([sys.executable, "-B", str(self.script),
                                  "--target", str(self.path)], capture_output=True, check=False)
        self.assertEqual(process.returncode,0, process.stderr)
        report = json.loads(process.stdout)
        self.assertTrue(report["tracked_scan_complete"])
        self.assertFalse(report["ram_measured"])
        self.assertFalse(report["cleanup_performed"])
        self.assertEqual(report["tracked_logical_bytes_observed"],88)
        self.assertEqual(report["categories"]["debug/deps"]["bytes_by_kind"],{"exe":11})
        self.assertEqual(report["categories"]["debug/incremental"]["bytes_by_kind"],{"state_bin":23})
        self.assertEqual(report["categories"]["release/deps"]["status"],"absent")
        self.assertNotIn("private", str(report))
        self.assertNotIn("external-name", str(report))
        self.assertNotIn("never-scanned.exe", str(report))
        self.assertEqual((self.path/"untracked/never-scanned.exe").stat().st_size,73)

    def test_budgets_are_opt_in_and_incomplete_is_not_a_pass(self):
        usage = lambda _: SimpleNamespace(free=80)
        at = meter.status(self.path, usage=usage, min_free=80, max_tracked=88)
        self.assertEqual(at["holds"],[])
        denied = meter.status(self.path, usage=usage, min_free=81, max_tracked=87)
        self.assertEqual(denied["holds"],["free_space_below_requested_minimum",
            "observed_tracked_bytes_above_requested_budget"])
        partial = meter.status(self.path, max_entries=1, usage=usage, max_tracked=1_000)
        self.assertFalse(partial["tracked_scan_complete"])
        self.assertEqual(partial["entries_examined"],1)
        self.assertEqual(partial["holds"],["tracked_budget_incomplete_scan"])
        self.assertEqual(meter.status(self.path,max_entries=1,usage=usage)["holds"],[])
        denied = subprocess.run([sys.executable,"-B",str(self.script),
                                  "--target",str(self.path),"--max-tracked-gib","0"],
                                 capture_output=True,check=False)
        self.assertEqual(denied.returncode,2)
        self.assertFalse(json.loads(denied.stdout)["cleanup_performed"])

    def test_reparse_or_link_metadata_is_never_traversed(self):
        path = self.path/"debug/deps/pseudo-link"
        path.mkdir()
        (path/"unexamined.exe").write_bytes(b"x"*1000)
        # Windows DirEntry may omit inode data; simulate only the native
        # reparse bit at the enumeration boundary, then check no child is visited.
        original_scan = meter.os.scandir
        opened = []
        class Entry:
            name = "pseudo-link"
            def stat(self, *, follow_symlinks):
                assert not follow_symlinks
                return SimpleNamespace(st_mode=0, st_file_attributes=0x400)
        class Directory:
            def __init__(self, directory):
                opened.append(str(directory))
                self.scan = original_scan(directory)
            def __enter__(self):
                return (Entry() if item.name == "pseudo-link" else item for item in self.scan)
            def __exit__(self, *_):
                self.scan.close()
        with patch.object(meter.os,"scandir",side_effect=Directory):
            report = meter.status(self.path)
        self.assertFalse(any(p.endswith("pseudo-link") for p in opened))
        self.assertEqual(report["tracked_logical_bytes_observed"],88)
        self.assertEqual(report["categories"]["debug/deps"]["links_or_reparse_skipped"],1)
        self.assertFalse(report["tracked_scan_complete"])
        self.assertEqual((path/"unexamined.exe").stat().st_size,1000)
        self.assertTrue(meter.linked(SimpleNamespace(st_mode=0, st_file_attributes=0x400)))

    def test_fresh_checkout_missing_target_is_friendly_and_read_only(self):
        root = self.script.parent.parent
        fresh = root / "fresh"
        script = fresh / "tools" / self.script.name
        script.parent.mkdir(parents=True)
        script.write_bytes(self.script.read_bytes())
        target = fresh / "target"
        result = subprocess.run([sys.executable, "-B", str(script), "--target", str(target)],
                                capture_output=True, check=False)
        self.assertEqual(result.returncode, 2)
        self.assertIn(b"select an existing ordinary local target in this checkout", result.stderr)
        self.assertNotIn(b"Traceback", result.stderr)
        self.assertFalse(target.exists())

    def test_cli_rejects_outside_checkout_target_without_inspection(self):
        with patch.object(meter,"status",side_effect=AssertionError("unexpected outside scan")), patch("sys.stderr",new=io.StringIO()):
            with self.assertRaises(SystemExit) as denied:
                meter.main(["--target",str(meter.PROJECT/"assets")])
        self.assertEqual(denied.exception.code,2)


if __name__ == "__main__":
    unittest.main()
