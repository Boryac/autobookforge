"""Stdlib unittest coverage for tools/local_rust.py (synthetic, no Cargo)."""
import io, json, os, stat, sys, tempfile, unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))
import local_rust  # noqa: E402

REGULAR, DIRECTORY, SYMLINK = stat.S_IFREG | 0o644, stat.S_IFDIR | 0o755, stat.S_IFLNK | 0o777

def fake(mode, size=0, file_attributes=0, reparse_tag=0):
    return SimpleNamespace(st_mode=mode, st_size=size, st_file_attributes=file_attributes, st_reparse_tag=reparse_tag)

def lstat_map(overrides):
    real = os.lstat
    keyed = {os.path.normcase(os.fspath(local_rust._native(Path(p)))): s for p, s in overrides.items()}
    def _lstat(path):
        key = os.path.normcase(os.fspath(path))
        return keyed[key] if key in keyed else real(path)
    return _lstat

class LocalRustPreflightTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name).resolve() / "build"
        (self.root / "native").mkdir(parents=True)
        (self.root / "tmp").mkdir()
        self.marker = self.root / local_rust.SCOPE_FILE
        self.marker.write_text(local_rust.SCOPE_VALUE, encoding="utf-8")
        (self.root / "validation.log").write_text("prior log", encoding="utf-8")
        (self.root / "logs").mkdir()
        (self.root / "logs" / "old-run.log").write_text("ignored", encoding="utf-8")
    def usage(self, free):
        return lambda _path: SimpleNamespace(free=free)
    def run_cli(self, *args):
        out = io.StringIO()
        with redirect_stdout(out):
            code = local_rust.main(list(args))
        return code, json.loads(out.getvalue())
    def test_admits_bom_newline_and_ignores_unrelated_root_logs(self):
        self.marker.write_bytes(b"\xef\xbb\xbf" + local_rust.SCOPE_VALUE.encode() + b"\r\n")
        (self.root / "native" / "artifact.bin").write_bytes(b"abc")
        (self.root / "tmp" / "scratch.bin").write_bytes(b"12345")
        with mock.patch.object(local_rust, "disk_usage", self.usage(local_rust.MIN_FREE_BYTES)):
            code, report = self.run_cli("--root", str(self.root))
        self.assertEqual((code, report["exit_code"], report["observations"]["combined_logical_bytes"]), (0, 0, 8))
        self.assertEqual(report["cargo_env"], {
            "CARGO_BUILD_JOBS": "1", "CARGO_INCREMENTAL": "0", "CARGO_PROFILE_DEV_DEBUG": "0",
            "CARGO_TARGET_DIR": str(self.root / "native"), "CARGO_BUILD_TARGET_DIR": str(self.root / "native"), "CARGO_BUILD_BUILD_DIR": str(self.root / "native"),
            "TEMP": str(self.root / "tmp"), "TMP": str(self.root / "tmp"),
        })
        self.assertNotIn("CARGO_HOME", report["cargo_env"])
        self.assertTrue(report["admitted"] and report["pre_build_admission_only"])
        self.assertTrue((self.root / "validation.log").exists() and (self.root / "logs" / "old-run.log").exists())
        self.assertEqual(local_rust.DEFAULT_ROOT, Path(r"D:\AutoBookForge-Dot-Validation"))
    def test_marker_bounds_and_missing_directory(self):
        self.marker.write_text(local_rust.SCOPE_VALUE + "\n\n", encoding="utf-8")
        bad = local_rust.preflight(self.root, usage=self.usage(local_rust.MIN_FREE_BYTES))
        self.assertEqual([r["code"] for r in bad["refusals"]], ["scope_marker_mismatch"])
        self.marker.write_text(local_rust.SCOPE_VALUE, encoding="utf-8")
        (self.root / "tmp").rmdir()
        missing = local_rust.preflight(self.root, usage=self.usage(local_rust.MIN_FREE_BYTES))
        self.assertEqual([r["code"] for r in missing["refusals"]], ["missing_directory"])
    def test_combined_budget_threshold_and_low_free_space(self):
        n, t = self.root / "native" / "n.bin", self.root / "tmp" / "t.bin"
        n.write_bytes(b"n")
        t.write_bytes(b"t")
        half = 2 * local_rust.GIB
        with mock.patch.object(local_rust, "lstat", lstat_map({n: fake(REGULAR, size=half), t: fake(REGULAR, size=half - 1)})):
            ok = local_rust.preflight(self.root, usage=self.usage(local_rust.MIN_FREE_BYTES))
        self.assertTrue(ok["admitted"])
        self.assertEqual(ok["observations"]["combined_logical_bytes"], local_rust.MAX_COMBINED_BYTES - 1)
        with mock.patch.object(local_rust, "lstat", lstat_map({n: fake(REGULAR, size=half), t: fake(REGULAR, size=half)})):
            over = local_rust.preflight(self.root, usage=self.usage(local_rust.MIN_FREE_BYTES))
        self.assertEqual((over["admitted"], over["exit_code"], over["observations"]["combined_logical_bytes"]), (False, 2, local_rust.MAX_COMBINED_BYTES))
        self.assertEqual([r["code"] for r in over["refusals"]], ["combined_budget"])
        low = local_rust.preflight(self.root, usage=self.usage(local_rust.MIN_FREE_BYTES - 1))
        self.assertEqual((low["admitted"], [r["code"] for r in low["refusals"]]), (False, ["low_free_space"]))
    def test_junction_reparse_and_symlink_entries_refused(self):
        junction = self.root / "native" / "junction-like"
        junction.mkdir()
        with mock.patch.object(local_rust, "lstat", lstat_map({junction: fake(DIRECTORY, file_attributes=local_rust.REPARSE_POINT)})):
            report = local_rust.preflight(self.root, usage=self.usage(local_rust.MIN_FREE_BYTES))
        self.assertEqual([r["code"] for r in report["refusals"]], ["link_or_reparse"])
        self.assertEqual(report["refusals"][0]["path"], str(junction))
        link = self.root / "tmp" / "link.bin"
        link.write_bytes(b"x")
        with mock.patch.object(local_rust, "lstat", lstat_map({link: fake(SYMLINK)})):
            report = local_rust.preflight(self.root, usage=self.usage(local_rust.MIN_FREE_BYTES))
        self.assertEqual([r["code"] for r in report["refusals"]], ["link_or_reparse"])
    def test_entry_limit_is_bounded(self):
        for name in ("a.tmp", "b.tmp"):
            (self.root / "tmp" / name).write_bytes(b"x")
        with mock.patch.object(local_rust, "MAX_ENTRIES", 1):
            report = local_rust.preflight(self.root, usage=self.usage(local_rust.MIN_FREE_BYTES))
        self.assertEqual(([r["code"] for r in report["refusals"]], report["observations"]["entries_examined"]), (["entry_limit"], 2))

    def test_plain_invocation_runs_no_cargo(self):
        with mock.patch.object(local_rust, "disk_usage", self.usage(local_rust.MIN_FREE_BYTES)), \
             mock.patch.object(local_rust.subprocess, "run") as run:
            code, report = self.run_cli("--root", str(self.root))
        self.assertEqual(code, 0)
        self.assertNotIn("check", report)
        run.assert_not_called()
    def test_check_refuses_non_default_root_without_cargo(self):
        with mock.patch.object(local_rust, "preflight") as preflight, \
             mock.patch.object(local_rust.subprocess, "run") as run:
            code, report = self.run_cli("--check", "--root", str(self.root))
        self.assertEqual((code, report["exit_code"]), (2, 2))
        self.assertIn("non_default_root", [r["code"] for r in report["refusals"]])
        self.assertFalse(report["admitted"] or report["check"]["ran"])
        self.assertTrue(report["read_only"] and report["pre_build_admission_only"])
        preflight.assert_not_called()
        run.assert_not_called()
    def test_check_holds_at_thresholds_without_cargo(self):
        with mock.patch.object(local_rust, "DEFAULT_ROOT", self.root), \
             mock.patch.object(local_rust, "disk_usage", self.usage(local_rust.MIN_FREE_BYTES - 1)), \
             mock.patch.object(local_rust.subprocess, "run") as run:
            code, report = self.run_cli("--check")
        self.assertEqual((code, [r["code"] for r in report["refusals"]]), (2, ["low_free_space"]))
        self.assertFalse(report["check"]["ran"])
        self.assertTrue(report["read_only"] and report["pre_build_admission_only"])
        run.assert_not_called()
        n = self.root / "native" / "big.bin"
        n.write_bytes(b"x")
        with mock.patch.object(local_rust, "DEFAULT_ROOT", self.root), \
             mock.patch.object(local_rust, "disk_usage", self.usage(local_rust.MIN_FREE_BYTES)), \
             mock.patch.object(local_rust, "lstat", lstat_map({n: fake(REGULAR, size=local_rust.MAX_COMBINED_BYTES)})), \
             mock.patch.object(local_rust.subprocess, "run") as run:
            code, report = self.run_cli("--check")
        self.assertEqual((code, [r["code"] for r in report["refusals"]]), (2, ["combined_budget"]))
        self.assertFalse(report["check"]["ran"])
        self.assertTrue(report["read_only"] and report["pre_build_admission_only"])
        run.assert_not_called()
    def test_check_admits_default_root_and_invokes_cargo_once(self):
        native, tmp = str(self.root / "native"), str(self.root / "tmp")
        before = sorted(p.relative_to(self.root).as_posix() for p in self.root.rglob("*"))
        with mock.patch.object(local_rust, "DEFAULT_ROOT", self.root), \
             mock.patch.object(local_rust, "disk_usage", self.usage(local_rust.MIN_FREE_BYTES)), \
             mock.patch.dict(os.environ, {"CARGO_HOME": r"C:\sentinel-cargo-home", "CARGO_BUILD_TARGET_DIR": r"E:\alt-target", "CARGO_BUILD_BUILD_DIR": r"E:\alt-build"}), \
             mock.patch.object(local_rust.subprocess, "run", return_value=SimpleNamespace(returncode=0)) as run:
            code, report = self.run_cli("--check")
        self.assertEqual((code, report["exit_code"]), (0, 0))
        run.assert_called_once()
        args, kwargs = run.call_args
        self.assertEqual(args[0], local_rust.CHECK_ARGV)
        self.assertEqual(args[0], ["cargo", "check", "--offline", "--locked", "--workspace", "--manifest-path", str(local_rust.REPO_ROOT / "Cargo.toml")])
        self.assertEqual(kwargs["cwd"], str(local_rust.REPO_ROOT))
        self.assertIs(kwargs["shell"], False)
        self.assertIs(kwargs["check"], False)
        env = kwargs["env"]
        self.assertEqual((env["CARGO_BUILD_JOBS"], env["CARGO_INCREMENTAL"], env["CARGO_PROFILE_DEV_DEBUG"]), ("1", "0", "0"))
        self.assertEqual((env["CARGO_TARGET_DIR"], env["CARGO_BUILD_TARGET_DIR"], env["CARGO_BUILD_BUILD_DIR"]), (native, native, native))
        self.assertEqual((env["TEMP"], env["TMP"]), (tmp, tmp))
        self.assertEqual(env["CARGO_HOME"], r"C:\sentinel-cargo-home")
        self.assertTrue(report["check"]["ran"])
        self.assertEqual((report["check"]["exit_code"], report["check"]["post_check"]["admitted"]), (0, True))
        self.assertFalse(report["read_only"] or report["pre_build_admission_only"])
        self.assertTrue(report["check"]["post_check"]["read_only"])
        self.assertFalse(report["runtime_ram_cap"] or report["check"]["post_check"]["runtime_ram_cap"])
        self.assertFalse(report["cleanup_performed"] or report["check"]["post_check"]["cleanup_performed"])
        after = sorted(p.relative_to(self.root).as_posix() for p in self.root.rglob("*"))
        self.assertEqual(before, after)
    def test_check_returns_child_status(self):
        with mock.patch.object(local_rust, "DEFAULT_ROOT", self.root), \
             mock.patch.object(local_rust, "disk_usage", side_effect=[
                 SimpleNamespace(free=local_rust.MIN_FREE_BYTES),
                 SimpleNamespace(free=local_rust.MIN_FREE_BYTES - 1),
             ]), \
             mock.patch.object(local_rust.subprocess, "run", return_value=SimpleNamespace(returncode=101)) as run:
            code, report = self.run_cli("--check")
        run.assert_called_once()
        self.assertEqual((code, report["exit_code"], report["check"]["exit_code"]), (101, 101, 101))
        self.assertTrue(report["check"]["ran"])
        self.assertFalse(report["check"]["post_check"]["admitted"])
        self.assertEqual([r["code"] for r in report["check"]["post_check"]["refusals"]], ["low_free_space"])
        self.assertFalse(report["read_only"] or report["pre_build_admission_only"])
        self.assertTrue(report["check"]["post_check"]["read_only"])
    def test_check_fails_closed_on_bad_postflight_after_child_success(self):
        output = self.root / "native" / "test-output.bin"
        output.write_bytes(b"x")
        real_stat = local_rust.lstat
        for problem in ("low_free_space", "combined_budget", "unreadable"):
            with self.subTest(problem=problem):
                child_finished = False

                def finish_child(*_args, **_kwargs):
                    nonlocal child_finished
                    child_finished = True
                    return SimpleNamespace(returncode=0)

                def usage_after_child(path):
                    if child_finished and problem == "unreadable":
                        raise OSError("volume measurement unavailable")
                    free = local_rust.MIN_FREE_BYTES
                    return SimpleNamespace(free=free - int(child_finished and problem == "low_free_space"))

                def stat_after_child(path):
                    if child_finished and problem == "combined_budget" and path == local_rust._native(output):
                        return fake(REGULAR, size=local_rust.MAX_COMBINED_BYTES)
                    return real_stat(path)

                with mock.patch.object(local_rust, "DEFAULT_ROOT", self.root), \
                     mock.patch.object(local_rust, "disk_usage", usage_after_child), \
                     mock.patch.object(local_rust, "lstat", stat_after_child), \
                     mock.patch.object(local_rust.subprocess, "run", side_effect=finish_child) as run:
                    code, report = self.run_cli("--check")
                run.assert_called_once()
                self.assertTrue(report["admitted"])
                self.assertTrue(report["check"]["ran"])
                post = report["check"]["post_check"]
                self.assertEqual([r["code"] for r in post["refusals"]], [problem])
                self.assertEqual((code, report["exit_code"], report["check"]["exit_code"], post["exit_code"]),
                                 (3, 3, 0, 2))

    def test_check_launch_failure_is_refused(self):
        with mock.patch.object(local_rust, "DEFAULT_ROOT", self.root), \
             mock.patch.object(local_rust, "disk_usage", self.usage(local_rust.MIN_FREE_BYTES)), \
             mock.patch.object(local_rust.subprocess, "run", side_effect=FileNotFoundError("cargo")) as run:
            code, report = self.run_cli("--check")
        self.assertEqual((code, report["exit_code"]), (2, 2))
        self.assertIn("cargo_launch_failed", [r["code"] for r in report["refusals"]])
        self.assertFalse(report["check"]["ran"])
        self.assertTrue(report["read_only"] and report["pre_build_admission_only"])
        run.assert_called_once()
    def test_check_cli_runs_only_the_headless_binary(self):
        with mock.patch.object(local_rust, "DEFAULT_ROOT", self.root), \
             mock.patch.object(local_rust, "disk_usage", self.usage(local_rust.MIN_FREE_BYTES)), \
             mock.patch.object(local_rust.subprocess, "run", return_value=SimpleNamespace(returncode=0)) as run:
            code, report = self.run_cli("--check-cli")
        expected = ["cargo", "check", "--offline", "--locked", "-p", "abf-cli", "--bin", "abf",
                    "--manifest-path", str(local_rust.REPO_ROOT / "Cargo.toml")]
        self.assertEqual((code, report["check"]["command"]), (0, expected))
        run.assert_called_once()
        args, kwargs = run.call_args
        self.assertEqual(args[0], expected)
        self.assertEqual(kwargs["cwd"], str(local_rust.REPO_ROOT))
        self.assertIs(kwargs["shell"], False)
        env = kwargs["env"]
        self.assertEqual(env["CARGO_BUILD_JOBS"], "1")
        self.assertEqual(env["CARGO_TARGET_DIR"], str(self.root / "native"))
        self.assertEqual(env["TMP"], str(self.root / "tmp"))
        self.assertTrue(report["check"]["post_check"]["admitted"])

    def test_check_cli_refuses_non_default_root_and_bad_budget(self):
        with mock.patch.object(local_rust, "preflight") as preflight, \
             mock.patch.object(local_rust.subprocess, "run") as run:
            code, report = self.run_cli("--check-cli", "--root", str(self.root))
        self.assertEqual((code, [r["code"] for r in report["refusals"]]), (2, ["non_default_root"]))
        self.assertFalse(report["check"]["ran"])
        preflight.assert_not_called()
        run.assert_not_called()

        with mock.patch.object(local_rust, "DEFAULT_ROOT", self.root), \
             mock.patch.object(local_rust, "disk_usage", self.usage(local_rust.MIN_FREE_BYTES - 1)), \
             mock.patch.object(local_rust.subprocess, "run") as run:
            code, report = self.run_cli("--check-cli")
        self.assertEqual((code, [r["code"] for r in report["refusals"]]), (2, ["low_free_space"]))
        self.assertFalse(report["check"]["ran"])
        run.assert_not_called()

    def test_check_cli_rejects_conflicts_and_passed_through_flags(self):
        for argv, error in [
            (["--check", "--check-cli"], "not allowed with argument"),
            (["--check-cli", "--features", "tauri"], "unrecognized arguments"),
            (["--check-c"], "unrecognized arguments"),
        ]:
            with self.subTest(argv=argv):
                stderr = io.StringIO()
                with mock.patch.object(local_rust.subprocess, "run") as run, redirect_stderr(stderr):
                    with self.assertRaises(SystemExit) as caught:
                        local_rust.main(argv)
                self.assertEqual(caught.exception.code, 2)
                self.assertIn(error, stderr.getvalue())
                run.assert_not_called()

    def test_check_rejects_unexpected_cargo_args(self):
        err = io.StringIO()
        with mock.patch.object(local_rust.subprocess, "run") as run, redirect_stderr(err):
            with self.assertRaises(SystemExit) as caught:
                local_rust.main(["--check", "--release"])
        self.assertEqual(caught.exception.code, 2)
        run.assert_not_called()

if __name__ == "__main__":
    unittest.main()
