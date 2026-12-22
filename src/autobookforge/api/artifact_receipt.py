"""Read an exact bounded EPUB byte receipt without publishing anything."""
from hashlib import sha256
from io import BytesIO
import os
from pathlib import Path
from stat import FILE_ATTRIBUTE_REPARSE_POINT, S_ISREG

EPUB_RECEIPT_LIMIT = 32 * 1024 * 1024
_CHUNK = 64 * 1024


class ArtifactReceiptError(ValueError):
    pass


def _identity(info):
    return info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, info.st_ctime_ns


def _regular_leaf(path):
    info = path.lstat()
    if not S_ISREG(info.st_mode) or getattr(info, "st_file_attributes", 0) & FILE_ATTRIBUTE_REPARSE_POINT:
        raise ArtifactReceiptError("Artifact must be an ordinary file.")
    return info


def _read_epub(path: Path, job_id: str, snapshot: BytesIO | None = None) -> dict:
    digest = sha256()
    count = 0
    flags = os.O_RDONLY | getattr(os, "O_BINARY", 0) | getattr(os, "O_NONBLOCK", 0) | getattr(os, "O_NOFOLLOW", 0)
    named_before = _regular_leaf(path)
    with os.fdopen(os.open(path, flags), "rb", buffering=0) as handle:
        before = os.fstat(handle.fileno())
        if not S_ISREG(before.st_mode) or not 0 < before.st_size <= EPUB_RECEIPT_LIMIT:
            raise ArtifactReceiptError("Artifact cannot be checked.")
        if (not S_ISREG(named_before.st_mode) or named_before.st_size != before.st_size
            or (before.st_ino and named_before.st_ino and (before.st_dev, before.st_ino) != (named_before.st_dev, named_before.st_ino))):
            raise ArtifactReceiptError("Artifact changed before checking.")
        remaining = before.st_size
        while remaining:
            chunk = handle.read(min(_CHUNK, remaining))
            if not chunk:
                raise ArtifactReceiptError("Artifact changed during checking.")
            count += len(chunk)
            remaining -= len(chunk)
            digest.update(chunk)
            if snapshot is not None:
                snapshot.write(chunk)
        if (handle.read(1) or _identity(before) != _identity(os.fstat(handle.fileno()))
            or _identity(named_before) != _identity(_regular_leaf(path))):
            raise ArtifactReceiptError("Artifact changed during checking.")
    return {"schema": "autobookforge.epub-byte-receipt.v1", "job_id": job_id,
            "format": "epub", "bytes": count, "sha256": digest.hexdigest()}


def read_epub_receipt(path: Path, job_id: str) -> dict:
    return _read_epub(path, job_id)


def read_epub_snapshot(path: Path, job_id: str, expected_sha256: str) -> bytes:
    with BytesIO() as snapshot:
        receipt = _read_epub(path, job_id, snapshot)
        if receipt["sha256"] != expected_sha256:
            raise ArtifactReceiptError("Artifact no longer matches its receipt.")
        return snapshot.getvalue()
