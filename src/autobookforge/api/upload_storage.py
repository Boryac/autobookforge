"""Private on-disk paths for uploads processed by the Web API."""

import errno
from os import SEEK_END
from pathlib import Path
from shutil import disk_usage
from tempfile import mkdtemp
from typing import BinaryIO


WEB_SOURCE_LIMIT_BYTES = 32 * 1024 * 1024
_COPY_CHUNK_BYTES = 64 * 1024


class UploadSourceTooLarge(ValueError):
    """The multipart spool declares more bytes than this Web source budget."""


class UploadCapacityError(OSError):
    """A local upload space check failed before creating any job paths."""


def stage_uploaded_manuscript(
    upload_root: Path, output_root: Path, filename: str, source: BinaryIO
) -> tuple[Path, Path, int]:
    """Stage a validated basename and reserve an exclusive output directory."""
    # Observe the seekable multipart spool without consuming any manuscript bytes.
    position = source.tell()
    try:
        remaining = max(0, source.seek(0, SEEK_END) - position)
    finally:
        source.seek(position)
    if remaining > WEB_SOURCE_LIMIT_BYTES:
        raise UploadSourceTooLarge("Web manuscript exceeds its source limit.")
    # Leave one copy chunk of slack on both destinations. This check reserves
    # nothing and does not estimate the eventual export size.
    if (disk_usage(upload_root).free < remaining + _COPY_CHUNK_BYTES
            or disk_usage(output_root).free < _COPY_CHUNK_BYTES):
        raise UploadCapacityError(errno.ENOSPC, "Insufficient space for a new Web upload.")
    upload_dir = Path(mkdtemp(prefix="job-", dir=upload_root))
    output_dir = Path(mkdtemp(prefix="job-", dir=output_root))
    manuscript = upload_dir / filename
    size = 0
    with manuscript.open("wb") as destination:
        while chunk := source.read(_COPY_CHUNK_BYTES):
            destination.write(chunk)
            size += len(chunk)
    return manuscript, output_dir, size
