"""Opt-in smoke test for same-folder EPUB palette cache invalidation.

Example: python tools/check_export_cache.py --abf <absolute executable> --out <new absolute directory>
The supplied executable is trusted local AutoBookForge CLI code. Outputs are kept
for inspection; this tool never overwrites a caller directory or deletes files.
"""
from __future__ import annotations

import argparse
import stat
import subprocess
import sys
import zipfile
from pathlib import Path

TITLE = "palette-cache-fixture"
MEMBER = "OEBPS/images/cover.svg"
MAX_EPUB = 1024 * 1024
MAX_COVER = 128 * 1024
TIMEOUT_SECONDS = 15


def reject_indirection(path: Path) -> None:
    for entry in (*reversed(path.parents), path):
        if ".." in entry.parts:
            raise ValueError(f"parent traversal not allowed: {path}")
        try:
            info = entry.lstat()
        except FileNotFoundError:
            continue
        if stat.S_ISLNK(info.st_mode) or (
            getattr(info, "st_file_attributes", 0)
            & getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x400)
        ):
            raise ValueError(f"symlink or reparse point not allowed: {entry}")


def write_fixture(folder: Path, palettes: tuple[int, ...]) -> None:
    folder.mkdir()
    (folder / "fixture.txt").write_text("雨停后，纸灯照亮石桥。\n\n船向远方驶去。\n", encoding="utf-8")
    for palette in palettes:
        (folder / f"palette-{palette}.toml").write_text(
            f"""[book]
title = "{TITLE}"
language = "zh-CN"

[style]
preset = "simple"

[visual]
palette = {palette}
cost_tier = "L0"
emit_artwork = false

[export]
formats = ["epub"]

[[chapters]]
source = "fixture.txt"
title = "石桥"
""",
            encoding="utf-8",
        )


def build(abf: Path, folder: Path, palette: int) -> tuple[bytes, bytes, int]:
    result = subprocess.run(
        [str(abf), "build", "--bookfile", str(folder / f"palette-{palette}.toml")],
        cwd=folder, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL, timeout=TIMEOUT_SECONDS, check=False,
    )
    if result.returncode != 0:
        raise ValueError(f"{folder.name} palette {palette}: build exited {result.returncode}")
    output = folder / "output"
    epub = output / f"{TITLE}.epub"
    sidecar = output / f"{TITLE}.cover.svg"
    epub_info = epub.stat()
    if not 0 < epub_info.st_size <= MAX_EPUB:
        raise ValueError(f"{folder.name}: unexpected EPUB byte size")
    if not 0 < sidecar.stat().st_size <= MAX_COVER:
        raise ValueError(f"{folder.name}: unexpected loose cover byte size")
    with zipfile.ZipFile(epub) as archive:
        members = [member for member in archive.infolist() if member.filename == MEMBER]
        if len(members) != 1 or not 0 < members[0].file_size <= MAX_COVER:
            raise ValueError(f"{folder.name}: missing, repeated or oversized archived cover")
        embedded = archive.read(members[0])
    return embedded, sidecar.read_bytes(), epub_info.st_mtime_ns


def check(abf: Path, out: Path) -> list[str]:
    if not abf.is_absolute() or not out.is_absolute():
        raise ValueError("--abf and --out must be absolute paths")
    reject_indirection(abf)
    reject_indirection(out)
    if not abf.is_file():
        raise ValueError("--abf must refer to an existing executable file")
    out.mkdir(exist_ok=False)

    shared = out / "shared"
    fresh = out / "fresh"
    write_fixture(shared, (0, 1))
    write_fixture(fresh, (1,))
    a, a_loose, _ = build(abf, shared, 0)
    b, b_loose, b_time = build(abf, shared, 1)
    fresh_b, fresh_loose, _ = build(abf, fresh, 1)
    warm_b, warm_loose, warm_time = build(abf, shared, 1)

    checks = [
        (a == a_loose, "initial palette A matches its loose cover"),
        (fresh_b == fresh_loose, "fresh palette B matches its loose cover"),
        (a != fresh_b, "palette change has a visible effect in the fresh control"),
        (b_loose == fresh_b, "same-folder B loose cover matches fresh B"),
        (b == fresh_b and b == b_loose and b != a,
         "same-folder B EPUB embeds palette B, not A"),
        (warm_b == fresh_b and warm_b == warm_loose, "warm B still embeds palette B"),
        (b_time == warm_time, "unchanged warm B did not rewrite its EPUB"),
    ]
    for ok, label in checks:
        print(f"{'PASS' if ok else 'FAIL'}: {label}")
    return [label for ok, label in checks if not ok]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--abf", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    try:
        return 1 if check(args.abf, args.out) else 0
    except (OSError, ValueError, RuntimeError, subprocess.TimeoutExpired, zipfile.BadZipFile) as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
