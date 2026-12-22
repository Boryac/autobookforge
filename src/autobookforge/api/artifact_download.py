"""Send only the exact bounded EPUB snapshot named by a current job receipt."""
from __future__ import annotations

import asyncio
from pathlib import Path
import re

from .artifact_receipt import ArtifactReceiptError, read_epub_snapshot

_ERRORS = {
    400: b'{"detail":"Invalid EPUB receipt."}',
    404: b'{"detail":"Current EPUB is unavailable."}',
    409: b'{"detail":"Current EPUB no longer matches its receipt."}',
    429: b'{"detail":"Another EPUB operation is in progress. Try again."}',
}
_CHUNK = 64 * 1024


async def _reply_error(send, status):
    data = _ERRORS[status]
    await send({"type": "http.response.start", "status": status, "headers": [
        (b"cache-control", b"no-store"), (b"content-type", b"application/json"),
        (b"content-length", str(len(data)).encode("ascii")),
    ]})
    await send({"type": "http.response.body", "body": data})


def _read(path_for_job, job_id, digest):
    recorded = path_for_job(job_id)
    if recorded is None:
        raise FileNotFoundError
    epub = read_epub_snapshot(Path(recorded), job_id, digest)
    if path_for_job(job_id) != recorded:
        raise ArtifactReceiptError("Completed job changed during the verified read.")
    return epub


async def send_receipt_bound_epub(send, *, job_id, digest, path_for_job, slot):
    """Share one snapshot slot with other exact Web artifact operations."""
    if not isinstance(digest, str) or re.fullmatch(r"[0-9a-f]{64}", digest) is None:
        return await _reply_error(send, 400)
    if not slot.acquire(blocking=False):
        return await _reply_error(send, 429)
    read = None
    try:
        # A cancelled response must not free capacity while its sync file
        # reader is still running. The callback owns the release in that case.
        read = asyncio.create_task(asyncio.to_thread(_read, path_for_job, job_id, digest))
        try:
            epub = await asyncio.shield(read)
        except FileNotFoundError:
            return await _reply_error(send, 404)
        except (OSError, ArtifactReceiptError):
            return await _reply_error(send, 409)
        await send({"type": "http.response.start", "status": 200, "headers": [
            (b"cache-control", b"no-store"), (b"x-content-type-options", b"nosniff"),
            (b"content-type", b"application/epub+zip"),
            (b"content-length", str(len(epub)).encode("ascii")),
            (b"content-disposition", b'attachment; filename="verified-' + digest[:12].encode("ascii") + b'.epub"'),
            (b"x-autobookforge-sha256", digest.encode("ascii")),
        ]})
        for start in range(0, len(epub), _CHUNK):
            end = min(start + _CHUNK, len(epub))
            await send({"type": "http.response.body", "body": epub[start:end], "more_body": end < len(epub)})
    finally:
        if read is not None and not read.done():
            def release(completed):
                if not completed.cancelled():
                    completed.exception()
                slot.release()
            read.add_done_callback(release)
        else:
            slot.release()
