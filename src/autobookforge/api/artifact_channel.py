"""Generic local editorial handoff checks for one exact EPUB, not a platform API."""
from hashlib import sha256
import struct

from .artifact_spine import ArtifactSpineError, inspect_epub_spine

LOCAL_REVIEW_PRESET = "local-editorial-epub"
_LOCAL_REVIEW_MAX_BYTES = 16 * 1024 * 1024
_MIME = b"application/epub+zip"


def _first_stored_mimetype(payload: bytes) -> bool:
    if len(payload) < 30 + 8 + len(_MIME) or not payload.startswith(b"PK\x03\x04"):
        return False
    _, _, flags, compression, _, _, _, stored_size, uncompressed_size, name_size, extra_size = struct.unpack_from(
        "<IHHHHHIIIHH", payload,
    )
    return (not flags & 0x09 and compression == 0 and stored_size == uncompressed_size == len(_MIME)
            and name_size == 8 and extra_size == 0 and payload[30:38] == b"mimetype"
            and payload[38:38 + len(_MIME)] == _MIME)


def check_local_editorial_channel(payload: bytes, expected_sha256: str) -> dict:
    if not isinstance(payload, bytes) or sha256(payload).hexdigest() != expected_sha256:
        raise ArtifactSpineError("Channel preflight does not match current EPUB receipt.")
    size_ok = 0 < len(payload) <= _LOCAL_REVIEW_MAX_BYTES
    marker_ok = _first_stored_mimetype(payload)
    try:
        inspect_epub_spine(payload, expected_sha256)
    except ArtifactSpineError:
        spine_ok = False
    else:
        spine_ok = True
    checks = [
        {"id": "size_at_most_16_mib", "state": "pass" if size_ok else "hold"},
        {"id": "first_stored_mimetype", "state": "pass" if marker_ok else "hold"},
        {"id": "local_xhtml_spine", "state": "pass" if spine_ok else "hold"},
    ]
    return {"schema": "autobookforge.epub-channel-preflight.v1", "preset": LOCAL_REVIEW_PRESET,
            "sha256": expected_sha256, "bytes": len(payload),
            "state": "pass" if size_ok and marker_ok and spine_ok else "hold", "checks": checks}
