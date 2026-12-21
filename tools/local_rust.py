"""Read-only preflight and opt-in offline locked Cargo checks for the dedicated Rust build root."""
from __future__ import annotations

import argparse, json, os, shutil, stat, subprocess
from pathlib import Path

DEFAULT_ROOT = Path(r"D:\AutoBookForge-Dot-Validation")
REPO_ROOT = Path(__file__).resolve().parent.parent
REPO_MANIFEST = REPO_ROOT / "Cargo.toml"
CHECK_ARGV = ["cargo", "check", "--offline", "--locked", "--workspace", "--manifest-path", str(REPO_MANIFEST)]
CHECK_CLI_ARGV = ["cargo", "check", "--offline", "--locked", "-p", "abf-cli", "--bin", "abf",
                  "--manifest-path", str(REPO_MANIFEST)]
SCOPE_FILE = "dot-scope.txt"
SCOPE_VALUE = "Boryac/autobookforge:dot/prd-v2-next"
GIB = 1024 ** 3
MIN_FREE_BYTES = 8 * GIB
MAX_COMBINED_BYTES = 4 * GIB
MAX_ENTRIES = 100_000
MAX_MARKER_BYTES = 256
REPARSE_POINT = 0x400
EXIT_REFUSED = 2
EXIT_POST_CHECK_FAILED = 3

lstat = os.lstat
scandir = os.scandir
disk_usage = shutil.disk_usage

class Refusal(Exception):
    def __init__(self, code, detail, path=None):
        super().__init__(detail)
        self.row = {"code": code, "detail": detail}
        if path is not None:
            self.row["path"] = str(path)

def _native(path):
    name = os.fspath(path)
    return "\\\\?\\" + name if os.name == "nt" and not name.startswith("\\\\?\\") else name

def _linked(info):
    return stat.S_ISLNK(info.st_mode) or bool(getattr(info, "st_file_attributes", 0) & REPARSE_POINT) or bool(getattr(info, "st_reparse_tag", 0))

def _lstat(path, code, label):
    try:
        return lstat(_native(path))
    except FileNotFoundError as exc:
        raise Refusal(code, f"{label} missing: {path}", path) from exc
    except OSError as exc:
        raise Refusal("unreadable", f"cannot stat {label} {path}: {exc}", path) from exc

def _ordinary_root(path):
    text, raw = os.fspath(path), Path(path)
    if not text or text in {".", ".."} or any(part in {".", ".."} for part in raw.parts):
        raise Refusal("root_traversal", "build root path is empty or has . or .. segments", path)
    if not raw.is_absolute():
        raw = Path.cwd() / raw
    if os.name == "nt" and (len(raw.drive) != 2 or raw.drive[1] != ":"):
        raise Refusal("not_fixed_local_drive", "build root must be on a local drive", raw)
    current = Path(raw.anchor)
    for part in (None, *raw.parts[1:]):
        current = current if part is None else current / part
        info = _lstat(current, "root_missing", "build root component")
        if _linked(info): raise Refusal("link_or_reparse", f"link or reparse point in root path: {current}", current)
        if not stat.S_ISDIR(info.st_mode): raise Refusal("root_not_directory", f"root path component is not a directory: {current}", current)
    return raw

def _required_dir(root, name):
    path = root / name
    info = _lstat(path, "missing_directory", f"required directory {name}")
    if _linked(info): raise Refusal("link_or_reparse", f"{name} is a link or reparse point: {path}", path)
    if not stat.S_ISDIR(info.st_mode): raise Refusal("not_directory", f"{name} must be an ordinary directory: {path}", path)
    return path

def _check_marker(root):
    path = root / SCOPE_FILE
    info = _lstat(path, "scope_marker_missing", SCOPE_FILE)
    if _linked(info): raise Refusal("link_or_reparse", f"{SCOPE_FILE} is a link or reparse point: {path}", path)
    if not stat.S_ISREG(info.st_mode): raise Refusal("scope_marker_invalid", f"{SCOPE_FILE} must be an ordinary file", path)
    try:
        with open(_native(path), "rb") as handle:
            raw = handle.read(MAX_MARKER_BYTES + 1)
    except OSError as exc:
        raise Refusal("unreadable", f"cannot read scope marker: {exc}", path) from exc
    try:
        text = raw.decode("utf-8-sig") if len(raw) <= MAX_MARKER_BYTES else None
    except UnicodeDecodeError:
        text = None
    if text is not None:
        text = text[:-2] if text.endswith("\r\n") else text[:-1] if text.endswith("\n") else text
    if text != SCOPE_VALUE:
        raise Refusal("scope_marker_mismatch", f"scope marker must be exactly {SCOPE_VALUE!r}", path)

def _walk_tree(start, counter, label):
    total, todo = 0, [start]
    while todo:
        current = todo.pop()
        try:
            with scandir(_native(current)) as entries:
                for entry in entries:
                    child = current / entry.name
                    counter[0] += 1
                    if counter[0] > MAX_ENTRIES:
                        raise Refusal("entry_limit", f"more than {MAX_ENTRIES} entries examined", child)
                    info = _lstat(child, "unreadable", f"{label} entry")
                    if _linked(info):
                        raise Refusal("link_or_reparse", f"{label} link or reparse point: {child}", child)
                    if stat.S_ISDIR(info.st_mode):
                        todo.append(child)
                    elif stat.S_ISREG(info.st_mode):
                        total += info.st_size
                    else:
                        raise Refusal("unreadable", f"{label} entry is not a regular file or directory: {child}", child)
        except OSError as exc:
            raise Refusal("unreadable", f"cannot read {label} directory {current}: {exc}", current) from exc
    return total

def preflight(root=DEFAULT_ROOT, *, usage=None):
    root_arg = Path(root)
    resolved = cargo_env = None
    counter = [0]
    obs = {"volume_free_bytes": None, "combined_logical_bytes": None, "entries_examined": 0}
    refusals = []
    try:
        resolved = _ordinary_root(root_arg)
        native, tmp = _required_dir(resolved, "native"), _required_dir(resolved, "tmp")
        _check_marker(resolved)
        cargo_env = {
            "CARGO_BUILD_JOBS": "1",
            "CARGO_INCREMENTAL": "0",
            "CARGO_PROFILE_DEV_DEBUG": "0",
            "CARGO_TARGET_DIR": str(native),
            "CARGO_BUILD_TARGET_DIR": str(native),
            "CARGO_BUILD_BUILD_DIR": str(native),
            "TEMP": str(tmp),
            "TMP": str(tmp),
        }
        total = _walk_tree(native, counter, "native") + _walk_tree(tmp, counter, "tmp")
        obs["combined_logical_bytes"] = total
        free = int((usage or disk_usage)(_native(resolved)).free)
        obs["volume_free_bytes"] = free
        if free < MIN_FREE_BYTES:
            refusals.append({"code": "low_free_space", "detail": f"volume free bytes {free} is below required {MIN_FREE_BYTES}"})
        if total >= MAX_COMBINED_BYTES:
            refusals.append({"code": "combined_budget", "detail": f"native+tmp logical bytes {total} reached limit {MAX_COMBINED_BYTES}"})
    except Refusal as exc:
        refusals.append(exc.row)
    except OSError as exc:
        refusals.append({"code": "unreadable", "detail": str(exc)})
    finally:
        obs["entries_examined"] = counter[0]
    admitted = not refusals
    return {
        "schema_version": 1, "pre_build_admission_only": True, "runtime_ram_cap": False, "read_only": True, "cleanup_performed": False,
        "scope": SCOPE_VALUE, "root": str(resolved if resolved is not None else root_arg), "admitted": admitted, "exit_code": 0 if admitted else EXIT_REFUSED,
        "limits": {"minimum_free_bytes": MIN_FREE_BYTES, "maximum_combined_logical_bytes": MAX_COMBINED_BYTES, "maximum_entries": MAX_ENTRIES},
        "observations": obs, "cargo_env": cargo_env, "refusals": refusals,
    }

EPILOG = f"""\
Existing layout: <root>/{SCOPE_FILE} ({SCOPE_VALUE}), <root>/native = CARGO_TARGET_DIR, <root>/tmp = TEMP/TMP.
CARGO_HOME is neither set nor changed by this tool. Refuse at <8 GiB free, >=4 GiB combined
native+tmp logical bytes, >{MAX_ENTRIES} scanned entries, links/reparse points, bad marker, or missing dirs.
Without a check flag: read-only pre-build admission; never creates/deletes files or runs Cargo.
--check selects the workspace; --check-cli selects only the abf-cli binary target and its dependencies.
Both are mutually exclusive, default root only, and run exactly one offline locked type check (no final link)
(shell=False, fixed manifest/cwd, one job, incremental off, dev debug 0, explicit target/temp overrides)
and reports the child status. Exit 3 means Cargo succeeded but post-check exceeded limits or
could not verify them; a nonzero Cargo status is preserved. This is not a runtime cap. No cleanup
or launcher path creation.
"""

def _root_key(path):
    return os.path.normcase(os.path.abspath(os.fspath(path)))

def _is_default_root(path):
    return _root_key(path) == _root_key(DEFAULT_ROOT)

def _refuse(report, code, detail, path=None):
    row = {"code": code, "detail": detail}
    if path is not None:
        row["path"] = str(path)
    report["refusals"].append(row)
    report["admitted"] = False
    report["exit_code"] = EXIT_REFUSED

def _run_check(report, root, command):
    env = os.environ.copy()
    env.update(report["cargo_env"])
    try:
        result = subprocess.run(command, cwd=str(REPO_ROOT), env=env, shell=False, check=False)
    except OSError as exc:
        _refuse(report, "cargo_launch_failed", f"cannot launch cargo: {exc}")
        return None
    return int(result.returncode), preflight(root)

def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, epilog=EPILOG,
                                     formatter_class=argparse.RawDescriptionHelpFormatter, allow_abbrev=False)
    parser.add_argument("--root", type=Path, default=DEFAULT_ROOT, help="existing dedicated build root (default: %(default)s)")
    checks = parser.add_mutually_exclusive_group()
    checks.add_argument("--check", dest="check_mode", action="store_const", const="--check",
                        help="after admission, run the fixed offline locked workspace check")
    checks.add_argument("--check-cli", dest="check_mode", action="store_const", const="--check-cli",
                        help="after admission, run the fixed offline locked abf CLI check")
    args = parser.parse_args(argv)
    non_default_check = args.check_mode is not None and not _is_default_root(args.root)
    if non_default_check:
        report = {
            "schema_version": 1, "pre_build_admission_only": True, "runtime_ram_cap": False, "read_only": True, "cleanup_performed": False,
            "scope": SCOPE_VALUE, "root": str(args.root),
            "limits": {"minimum_free_bytes": MIN_FREE_BYTES, "maximum_combined_logical_bytes": MAX_COMBINED_BYTES, "maximum_entries": MAX_ENTRIES},
            "observations": {"volume_free_bytes": None, "combined_logical_bytes": None, "entries_examined": 0},
            "cargo_env": None, "admitted": True, "exit_code": 0, "refusals": [],
        }
        _refuse(report, "non_default_root", f"{args.check_mode} only permits the default build root {DEFAULT_ROOT}", args.root)
    else:
        report = preflight(args.root)
    if args.check_mode is None:
        print(json.dumps(report, indent=2, sort_keys=True))
        return report["exit_code"]
    command = CHECK_CLI_ARGV if args.check_mode == "--check-cli" else CHECK_ARGV
    check = {
        "requested": True, "enforced": True, "ran": False,
        "command": list(command), "cwd": str(REPO_ROOT), "manifest_path": str(REPO_MANIFEST),
        "env_overrides": report["cargo_env"], "exit_code": None, "post_check": None,
    }
    report["check"] = check
    if not non_default_check and report["admitted"]:
        outcome = _run_check(report, args.root, command)
        if outcome is not None:
            code, post = outcome
            check["ran"] = True
            check["exit_code"] = code
            report["exit_code"] = EXIT_POST_CHECK_FAILED if code == 0 and not post["admitted"] else code
            report["read_only"] = False
            report["pre_build_admission_only"] = False
            check["post_check"] = {
                "admitted": post["admitted"], "exit_code": post["exit_code"],
                "observations": post["observations"], "refusals": post["refusals"],
                "read_only": True, "cleanup_performed": False, "runtime_ram_cap": False,
            }
    print(json.dumps(report, indent=2, sort_keys=True))
    return report["exit_code"]

if __name__ == "__main__":
    raise SystemExit(main())
