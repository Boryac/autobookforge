"""Bounded, local-only snapshot of a selected manuscript, configuration and EPUB."""
from __future__ import annotations

import argparse
from hashlib import sha256
from io import BytesIO
import json
import os
from pathlib import Path
import re
import stat
from tempfile import TemporaryDirectory
from unicodedata import category, normalize
from zipfile import BadZipFile, ZIP_STORED, ZipFile

from archive_epub_delivery import _digest, _unique, _write_new, verify_epub
from autobookforge.api.artifact_receipt import EPUB_RECEIPT_LIMIT, _identity, _regular_leaf
from autobookforge.api.artifact_spine import _bound_central_directory, inspect_epub_spine
from editorial_proposal import read_bounded

SCHEMA = "autobookforge.private-edition-snapshot.v1"
RECEIPT = "receipt.json"
# Archive member names are constants, never user paths or supplied filenames.
ROLES = {
    "source": ("source.bin", 4 * 1024 * 1024, {".txt", ".md", ".markdown"}),
    "configuration": ("configuration.bin", 256 * 1024, {".toml", ".json", ".yaml", ".yml"}),
    "epub": ("book.epub", EPUB_RECEIPT_LIMIT, {".epub"}),
}
RECEIPT_LIMIT = 4096
BUNDLE_LIMIT = sum(limit for _, limit, _ in ROLES.values()) + RECEIPT_LIMIT + 8192
WIN_RESERVED = re.compile(r"(?:CON|PRN|AUX|NUL|CLOCK\$|CONIN\$|CONOUT\$|(?:COM|LPT)[1-9¹²³])", re.I)


def _portable_leaf(name: str) -> str:
    if (not isinstance(name, str) or not name or name != normalize("NFC", name)
            or name != name.strip() or name.startswith(".") or name.endswith(".")
            or any(category(char).startswith("C") or char in '<>:"/\\|?*' for char in name)
            or len(name.encode("utf-8")) > 160
            or WIN_RESERVED.fullmatch(name.split(".", 1)[0].rstrip())):
        raise ValueError("Choose a portable ordinary local filename.")
    return name


def _local_leaf(path: Path) -> Path:
    if (str(path).startswith(("\\", "//")) or ".." in path.parts
            or (path.drive and not path.is_absolute())):
        raise ValueError("Choose a local path without parent traversal.")
    path = path.absolute()
    _portable_leaf(path.name)
    for folder in (path.parent, *path.parent.parents):
        info = folder.lstat()
        if not stat.S_ISDIR(info.st_mode) or getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
            raise ValueError("Choose an ordinary local parent without links or reparse points.")
    return path


def _snapshot_read(path: Path, limit: int) -> bytes:
    before = _regular_leaf(path)
    content = read_bounded(path, limit)
    if not content or len(content) != before.st_size or _identity(before) != _identity(_regular_leaf(path)):
        raise ValueError("Local file changed during reading or is empty.")
    return content


def _receipt(payloads: dict, names: dict) -> dict:
    return {"schema": SCHEMA, "members": {
        role: {"name": names[role], "bytes": len(payload), "sha256": sha256(payload).hexdigest()}
        for role, payload in payloads.items()
    }}


def _report(receipt: dict, bundle_hash: str, *, state: str) -> dict:
    return {**receipt, "archive_sha256": bundle_hash, "state": state,
            "source_export_lineage_verified": False, "publication_approved": False}


def create_snapshot(source: Path, configuration: Path, epub: Path, destination: Path, *,
                    source_sha256: str, configuration_sha256: str, epub_sha256: str) -> dict:
    destination = _local_leaf(destination)
    if destination.suffix.lower() != ".zip" or os.path.lexists(destination):
        raise ValueError("Choose a fresh local .zip destination.")
    paths = dict(zip(ROLES, map(_local_leaf, (source, configuration, epub)), strict=True))
    pins = dict(zip(ROLES, map(_digest, (source_sha256, configuration_sha256, epub_sha256)), strict=True))
    names, payloads = {}, {}
    for role, path in paths.items():
        _, limit, suffixes = ROLES[role]
        if path.suffix.lower() not in suffixes:
            raise ValueError("Input extension does not match its selected role.")
        names[role] = path.name
        content = verify_epub(path, pins[role]) if role == "epub" else _snapshot_read(path, limit)
        if role != "epub" and sha256(content).hexdigest() != pins[role]:
            raise ValueError("A selected local input does not match its exact SHA-256.")
        payloads[role] = content
    receipt = _receipt(payloads, names)
    bundle_hash = ""

    def write(path):
        nonlocal bundle_hash
        with ZipFile(path, "x", compression=ZIP_STORED) as bundle:
            for role, payload in payloads.items():
                bundle.writestr(ROLES[role][0], payload)
            bundle.writestr(RECEIPT, json.dumps(receipt, ensure_ascii=False, sort_keys=True,
                                               separators=(",", ":")).encode("utf-8"))
        if os.name == "posix":
            path.chmod(0o600)
        digest = sha256()
        with path.open("rb") as staged:
            for block in iter(lambda: staged.read(64 * 1024), b""):
                digest.update(block)
        bundle_hash = digest.hexdigest()

    _write_new(destination, ".zip", write)
    return _report(receipt, bundle_hash, state="archived_locally_only")


def _load_snapshot(path: Path, expected_hash: str | None = None) -> tuple[dict, str, dict]:
    path = _local_leaf(path)
    if path.suffix.lower() != ".zip":
        raise ValueError("Choose a private edition .zip snapshot.")
    raw = _snapshot_read(path, BUNDLE_LIMIT)
    digest = sha256(raw).hexdigest()
    if expected_hash is not None and digest != _digest(expected_hash):
        raise ValueError("Snapshot bytes differ from the selected archive receipt.")
    limits = {name: limit for name, limit, _ in ROLES.values()} | {RECEIPT: RECEIPT_LIMIT}
    if _bound_central_directory(raw) != len(limits):
        raise ValueError("Unexpected archive member count.")
    with ZipFile(BytesIO(raw)) as bundle:
        members = bundle.infolist()
        if (len(members) != len(limits) or {item.filename for item in members} != limits.keys() or bundle.comment):
            raise ValueError("Unexpected or repeated archive members.")
        contents = {}
        for item in members:
            max_bytes = limits[item.filename]
            kind = stat.S_IFMT(item.external_attr >> 16)
            if (item.filename != item.orig_filename or item.compress_type != ZIP_STORED or item.flag_bits
                    or kind not in (0, stat.S_IFREG) or item.is_dir() or item.extra or item.comment
                    or item.compress_size != item.file_size or not 0 < item.file_size <= max_bytes):
                raise ValueError("Unsupported archive member type or size.")
            with bundle.open(item) as member:
                actual = member.read(max_bytes + 1)
            if len(actual) != item.file_size:
                raise ValueError("Archive member length does not match.")
            contents[item.filename] = actual
    receipt = json.loads(contents.pop(RECEIPT).decode("utf-8"), object_pairs_hook=_unique)
    if (type(receipt) is not dict or receipt.keys() != {"schema", "members"} or receipt["schema"] != SCHEMA
            or type(receipt["members"]) is not dict or receipt["members"].keys() != ROLES.keys()):
        raise ValueError("Invalid private edition snapshot receipt.")
    names, payloads = {}, {}
    for role, (member, _, suffixes) in ROLES.items():
        record = receipt["members"][role]
        if type(record) is not dict or record.keys() != {"name", "bytes", "sha256"} or type(record["bytes"]) is not int:
            raise ValueError("Invalid snapshot member receipt.")
        names[role] = _portable_leaf(record["name"])
        if Path(names[role]).suffix.lower() not in suffixes:
            raise ValueError("Invalid snapshot member filename role.")
        payloads[role] = contents[member]
    if receipt != _receipt(payloads, names):
        raise ValueError("Archive receipt disagrees with its exact member bytes.")
    inspect_epub_spine(payloads["epub"], receipt["members"]["epub"]["sha256"])
    return receipt, digest, payloads


def inspect_snapshot(path: Path) -> dict:
    receipt, digest, _ = _load_snapshot(path)
    return _report(receipt, digest, state="verified_locally")


def restore_snapshot(bundle: Path, destination: Path, *, archive_sha256: str) -> dict:
    destination = _local_leaf(destination)
    if os.path.lexists(destination):
        raise FileExistsError("Choose a new restoration directory.")
    receipt, digest, payloads = _load_snapshot(bundle, _digest(archive_sha256))
    with TemporaryDirectory(prefix=".abf-private-restore-", dir=destination.parent) as folder:
        staged = Path(folder) / "ready"
        staged.mkdir()
        for role, payload in payloads.items():
            member = staged / receipt["members"][role]["name"]
            with member.open("xb") as output:
                output.write(payload)
            if os.name == "posix":
                member.chmod(0o600)
        if os.name == "nt":
            # On Windows the same-volume rename fails if the destination exists.
            os.rename(staged, destination)
        else:
            # mkdir and link have no-clobber semantics. On failure after mkdir
            # this fallback may leave a new incomplete directory, never overwrite.
            destination.mkdir(mode=0o700)
            for role, record in receipt["members"].items():
                name = record["name"]
                os.link(staged / name, destination / name)
    return _report(receipt, digest, state="restored_to_new_local_directory")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    create = actions.add_parser("create")
    for key in ("source", "configuration", "epub", "destination"):
        create.add_argument(key, type=Path)
    for key in ("source", "configuration", "epub"):
        create.add_argument(f"--{key}-sha256", required=True)
    inspect = actions.add_parser("inspect")
    inspect.add_argument("snapshot", type=Path)
    restore = actions.add_parser("restore")
    restore.add_argument("snapshot", type=Path)
    restore.add_argument("destination", type=Path)
    restore.add_argument("--archive-sha256", required=True)
    args = vars(parser.parse_args())
    action = args.pop("action")
    try:
        if action == "create":
            result = create_snapshot(**args)
        elif action == "inspect":
            result = inspect_snapshot(args["snapshot"])
        else:
            result = restore_snapshot(args["snapshot"], args["destination"], archive_sha256=args["archive_sha256"])
    except (OSError, ValueError, BadZipFile, RuntimeError, RecursionError):
        print(json.dumps({"state": "rejected", "message": "Snapshot verification failed or the destination is not fresh and local."}))
        return 1
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
