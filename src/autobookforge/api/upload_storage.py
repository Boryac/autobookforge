"""Private on-disk paths for uploads processed by the Web API."""

from pathlib import Path
from tempfile import mkdtemp
from typing import BinaryIO


def stage_uploaded_manuscript(
    upload_root: Path, output_root: Path, filename: str, source: BinaryIO
) -> tuple[Path, Path, int]:
    """Stage a validated basename and reserve an exclusive output directory."""
    upload_dir = Path(mkdtemp(prefix="job-", dir=upload_root))
    output_dir = Path(mkdtemp(prefix="job-", dir=output_root))
    manuscript = upload_dir / filename
    size = 0
    with manuscript.open("wb") as destination:
        while chunk := source.read(64 * 1024):
            destination.write(chunk)
            size += len(chunk)
    return manuscript, output_dir, size
