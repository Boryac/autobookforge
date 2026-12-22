"""Create, inspect, and restore an exact local EPUB snapshot without replacing files."""
from __future__ import annotations

import argparse
from hashlib import sha256
from io import BytesIO
import json
import os
from pathlib import Path
import re
import stat
import sys
from tempfile import TemporaryDirectory
from zipfile import BadZipFile, ZIP_STORED, ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))
from autobookforge.api.artifact_receipt import (
    EPUB_RECEIPT_LIMIT, _identity, _regular_leaf, read_epub_snapshot,
)
from autobookforge.api.artifact_spine import _bound_central_directory, inspect_epub_spine

_SCHEMA = "autobookforge.epub-local-archive.v1"
_RECEIPT_LIMIT = 2048
_BUNDLE_LIMIT = EPUB_RECEIPT_LIMIT + 8192


def _local(path: Path) -> Path:
    if path.as_posix().startswith("//"):
        raise ValueError("Choose a local path.")
    return path


def _digest(value: str) -> str:
    if not re.fullmatch("[0-9a-f]{64}", value):
        raise ValueError("Expected a lowercase SHA-256 receipt.")
    return value


def _read_bundle(path: Path) -> bytes:
    path = _local(path)
    named = _regular_leaf(path)
    flags = os.O_RDONLY | getattr(os,"O_NONBLOCK",0) | getattr(os,"O_BINARY",0) | getattr(os,"O_NOFOLLOW",0)
    with os.fdopen(os.open(path,flags),"rb") as stream:
        before = os.fstat(stream.fileno())
        if (not stat.S_ISREG(before.st_mode) or named.st_size != before.st_size
            or (before.st_ino and named.st_ino and (before.st_dev,before.st_ino) != (named.st_dev,named.st_ino))
            or not 0 < before.st_size <= _BUNDLE_LIMIT):
            raise ValueError("Unsupported or changed local bundle.")
        data = stream.read(before.st_size + 1)
        if (len(data) != before.st_size or _identity(before) != _identity(os.fstat(stream.fileno()))
            or _identity(named) != _identity(_regular_leaf(path))):
            raise ValueError("Bundle changed during checking.")
        return data


def _write_new(destination: Path, extension: str, writer) -> None:
    _local(destination)
    if destination.suffix.lower() != extension:
        raise ValueError("Use the requested destination extension.")
    parent = _local(destination.parent.resolve(strict=True))
    target = parent / destination.name
    if os.path.lexists(target):
        raise FileExistsError("Destination already exists.")
    # Both paths are in the same explicitly chosen directory. Unlike replacing
    # a name via rename, hard-link publication cannot clobber an existing file.
    with TemporaryDirectory(prefix=".abf-archive-",dir=parent) as temp:
        staged = Path(temp) / ("ready" + extension)
        writer(staged)
        os.link(staged, target)


def verify_epub(path: Path, expected_sha256: str) -> bytes:
    expected_sha256 = _digest(expected_sha256)
    original = read_epub_snapshot(_local(path),"offline",expected_sha256)
    inspect_epub_spine(original,expected_sha256)
    return original


def create_archive(source: Path, destination: Path, expected_sha256: str) -> dict:
    payload = verify_epub(source,expected_sha256)
    receipt = {"schema":_SCHEMA,"format":"epub","bytes":len(payload),"sha256":expected_sha256}
    def write(path: Path):
        with ZipFile(path,"x",compression=ZIP_STORED) as archive:
            archive.writestr("book.epub",payload)
            archive.writestr("receipt.json",json.dumps(receipt,sort_keys=True,separators=(",",":")).encode("utf-8"))
    _write_new(destination,".zip",write)
    return receipt


def _unique(pairs) -> dict:
    result = {}
    for name,value in pairs:
        if name in result:
            raise ValueError("Duplicate archive receipt key.")
        result[name] = value
    return result


def inspect_archive(bundle: Path) -> tuple[dict, bytes]:
    raw = _read_bundle(bundle)
    if _bound_central_directory(raw) != 2:
        raise ValueError("Expected exactly two archive members.")
    with ZipFile(BytesIO(raw)) as archive:
        entries = archive.infolist()
        if len(entries) != 2 or {entry.filename for entry in entries} != {"book.epub","receipt.json"}:
            raise ValueError("Unexpected or repeated archive member.")
        members = {}
        for entry in entries:
            max_bytes = EPUB_RECEIPT_LIMIT if entry.filename == "book.epub" else _RECEIPT_LIMIT
            if (entry.orig_filename != entry.filename or entry.compress_type != ZIP_STORED or entry.flag_bits & 0x09
                or stat.S_ISLNK(entry.external_attr >> 16) or not 0 < entry.file_size <= max_bytes):
                raise ValueError("Unsupported archive member type or size.")
            with archive.open(entry) as data:
                content = data.read(max_bytes+1)
            if len(content) != entry.file_size:
                raise ValueError("Archive member exceeds supported size.")
            members[entry.filename] = content
    receipt = json.loads(members["receipt.json"].decode("utf-8"),object_pairs_hook=_unique)
    payload = members["book.epub"]
    if (not isinstance(receipt,dict) or receipt.keys() != {"schema","format","bytes","sha256"}
        or receipt["schema"] != _SCHEMA or receipt["format"] != "epub"
        or type(receipt["bytes"]) is not int or receipt["bytes"] != len(payload)
        or not isinstance(receipt["sha256"],str) or receipt["sha256"] != sha256(payload).hexdigest()):
        raise ValueError("Archive receipt does not match exact EPUB bytes.")
    inspect_epub_spine(payload,receipt["sha256"])
    return receipt,payload


def restore_archive(bundle: Path, destination: Path, expected_sha256: str) -> dict:
    receipt, payload = inspect_archive(bundle)
    if _digest(expected_sha256) != receipt["sha256"]:
        raise ValueError("Restoration receipt differs from selected snapshot.")
    def write(path: Path):
        with path.open("xb") as stream:
            stream.write(payload)
    _write_new(destination,".epub",write)
    return receipt


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action",required=True)
    for action in ("create","restore"):
        cli = sub.add_parser(action)
        cli.add_argument("source",type=Path)
        cli.add_argument("destination",type=Path)
        cli.add_argument("--sha256",required=True)
    cli = sub.add_parser("inspect")
    cli.add_argument("source",type=Path)
    cli.add_argument("--current",type=Path)
    cli.add_argument("--current-sha256")
    args=parser.parse_args()
    try:
        if args.action == "create":
            report=create_archive(args.source,args.destination,args.sha256)
        elif args.action == "restore":
            report=restore_archive(args.source,args.destination,args.sha256)
        else:
            report,payload=inspect_archive(args.source)
            if (args.current is None) != (args.current_sha256 is None):
                raise ValueError("Current EPUB path and receipt must be provided together.")
            if args.current is not None:
                current=verify_epub(args.current,args.current_sha256)
                report=dict(report,current_sha256=args.current_sha256,current_bytes=len(current),current_matches=(payload==current))
    except (OSError,ValueError,BadZipFile,RuntimeError,NotImplementedError):
        print(json.dumps({"state":"rejected","message":"Archive verification failed or destination is not a new supported local path."}))
        return 1
    print(json.dumps(dict(report,state="verified"),ensure_ascii=False,indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
