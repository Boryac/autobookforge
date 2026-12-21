"""Read-only availability check for job-owned Web artifacts."""

from pathlib import Path
from stat import S_ISREG


def available_artifact(path: str | None) -> Path | None:
    """Return the recorded path only if it currently names a nonempty file."""
    if not path:
        return None
    artifact = Path(path)
    try:
        info = artifact.stat()
    except OSError:
        return None
    return artifact if S_ISREG(info.st_mode) and info.st_size > 0 else None
