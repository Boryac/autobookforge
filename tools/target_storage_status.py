"""Inspect build storage metadata; no cleanup or build is performed."""
import argparse
from collections import Counter
from decimal import Decimal
import json
import os
from pathlib import Path
import re
import shutil
import stat

PROJECT = Path(__file__).absolute().parent.parent
CATEGORIES = ("debug/deps", "debug/incremental", "debug/build", "release/deps",
              "release/incremental", "release/build", "abf-root-check-tmp")
KINDS = {".exe": "exe", ".dll": "dll", ".rlib": "rlib", ".rmeta": "rmeta", ".o": "object",
         ".bin": "state_bin", ".md": "markdown", ".epub": "epub"}
GIB = 1024 ** 3
DEFAULT_LIMIT = 350_000
HARD_LIMIT = 1_000_000


def linked(info):
    return stat.S_ISLNK(info.st_mode) or bool(getattr(info, "st_file_attributes", 0) & 0x400)


def native(path):
    name = os.fspath(path)
    return "\\\\?\\" + name if os.name == "nt" else name


def ordinary_root(path):
    path = Path(path).absolute()
    if any(part in {".", ".."} for part in path.parts[1:]):
        raise ValueError("target traversal")
    if os.name == "nt":
        import ctypes
        if not re.fullmatch(r"[A-Za-z]:", path.drive) or ctypes.windll.kernel32.GetDriveTypeW(path.anchor) != 3:
            raise ValueError("not a fixed local drive")
    current = Path(path.anchor)
    for part in path.parts[1:]:
        current = current / part
        info = os.lstat(native(current))
        if linked(info) or not stat.S_ISDIR(info.st_mode):
            raise ValueError("nonordinary target")
    return path


def category_root(target, relative):
    current = target
    for part in relative.split("/"):
        current = current / part
        try:
            info = os.lstat(native(current))
        except FileNotFoundError:
            return None, "absent"
        except OSError:
            return None, "unreadable"
        if linked(info) or not stat.S_ISDIR(info.st_mode):
            return None, "nonordinary"
    return current, "present"


def inspect_category(target, relative, remaining):
    root, state = category_root(target, relative)
    row = dict(status=state, entries_examined=0, files=0, logical_bytes_observed=0,
               links_or_reparse_skipped=0, unreadable_entries=0, bytes_by_kind={})
    if root is None:
        return row, remaining
    todo = [root]
    by_kind = Counter()
    while todo:
        current = todo.pop()
        try:
            here = os.lstat(native(current))
            if linked(here) or not stat.S_ISDIR(here.st_mode):
                row["unreadable_entries"] += 1
                continue
            with os.scandir(native(current)) as entries:
                for entry in entries:
                    if remaining == 0:
                        row["status"] = "entry_limit"
                        todo.clear()
                        break
                    remaining -= 1
                    row["entries_examined"] += 1
                    try:
                        item = entry.stat(follow_symlinks=False)
                        if linked(item):
                            row["links_or_reparse_skipped"] += 1
                        elif stat.S_ISDIR(item.st_mode):
                            todo.append(current / entry.name)
                        elif stat.S_ISREG(item.st_mode):
                            row["files"] += 1
                            row["logical_bytes_observed"] += item.st_size
                            by_kind[KINDS.get(Path(entry.name).suffix.lower(), "other")] += item.st_size
                        else:
                            row["unreadable_entries"] += 1
                    except OSError:
                        row["unreadable_entries"] += 1
        except OSError:
            row["unreadable_entries"] += 1
    if row["status"] != "entry_limit":
        row["status"] = "partial" if row["unreadable_entries"] or row["links_or_reparse_skipped"] else "complete"
    row["bytes_by_kind"] = dict(sorted(by_kind.items()))
    return row, remaining


def status(target, *, max_entries=DEFAULT_LIMIT, min_free=None, max_tracked=None, usage=None):
    target = ordinary_root(target)
    if not 1 <= max_entries <= HARD_LIMIT:
        raise ValueError("entry limit out of range")
    free = (usage or shutil.disk_usage)(native(target)).free
    rows = {}
    remaining = max_entries
    for kind in CATEGORIES:
        rows[kind], remaining = inspect_category(target, kind, remaining)
    complete = all(row["status"] in {"complete", "absent"} for row in rows.values())
    size = sum(row["logical_bytes_observed"] for row in rows.values())
    holds = []
    if min_free is not None and free < min_free:
        holds.append("free_space_below_requested_minimum")
    if max_tracked is not None:
        if size > max_tracked:
            holds.append("observed_tracked_bytes_above_requested_budget")
        elif not complete:
            holds.append("tracked_budget_incomplete_scan")
    return {
        "schema_version": 1, "scope": "Metadata of named build/cache/test categories in the selected local target only.",
        "read_only": True, "ram_measured": False, "cleanup_performed": False,
        "size_meaning": "Logical bytes, not allocated disk blocks; not the entire checkout. No linked entries followed.",
        "categories": rows, "tracked_logical_bytes_observed": size, "tracked_scan_complete": complete,
        "volume_free_bytes": free, "entry_limit": max_entries, "entries_examined": max_entries - remaining,
        "limits": {"minimum_volume_free_bytes": min_free, "maximum_tracked_logical_bytes": max_tracked},
        "holds": holds,
    }


def gib(text):
    if not re.fullmatch(r"[0-9]{1,6}(?:\.[0-9]{1,6})?", text):
        raise argparse.ArgumentTypeError("enter a nonnegative GiB limit with up to six decimals")
    return int((Decimal(text) * GIB).to_integral_value(rounding="ROUND_CEILING"))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", required=True, type=Path, help="This checkout's target directory or a scoped cache under it")
    parser.add_argument("--max-entries", type=int, default=DEFAULT_LIMIT)
    parser.add_argument("--min-free-gib", type=gib)
    parser.add_argument("--max-tracked-gib", type=gib)
    args = parser.parse_args(argv)
    try:
        target = args.target.absolute()
        target.relative_to(PROJECT / "target")
        report = status(target, max_entries=args.max_entries, min_free=args.min_free_gib, max_tracked=args.max_tracked_gib)
    except (OSError, ValueError):
        parser.error("select an existing ordinary local target in this checkout and an entry limit from 1 to 1000000")
    print(json.dumps(report, indent=2, sort_keys=True))
    return 2 if report["holds"] else 0


if __name__ == "__main__":
    raise SystemExit(main())
