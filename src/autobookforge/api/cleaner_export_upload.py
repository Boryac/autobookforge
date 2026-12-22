"""Explicit Web handoff from an exact reviewed cleaner draft to an EPUB download."""
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import BoundedSemaphore
from typing import BinaryIO

from .cleaner_preview_upload import CleanerPreviewBusy, verify_uploaded_cleaner
from ..core.confirmed_chapter_scope import MAX_MANIFEST
from ..core.reviewed_cleaner_export import render_reviewed_cleaner_epub, validate_edition_options

WEB_CLEANER_EPUB_LIMIT = 8 * 1024 * 1024
_EXPORT_SLOT = BoundedSemaphore(1)


def export_uploaded_reviewed_cleaner(
    stream: BinaryIO, filename: str | None, scope_stream: BinaryIO, scope_filename: str | None, *,
    confirmed: bool, title: str, author: str, style: str, language: str, **receipt,
) -> tuple[bytes, dict]:
    if confirmed is not True:
        raise ValueError("Explicit human review confirmation is required.")
    validate_edition_options(title, author, language, style)
    if (not isinstance(scope_filename, str) or not 0 < len(scope_filename) <= 160
            or not scope_filename.lower().endswith(".json")
            or any(c in '<>:"/\\|?*' or ord(c) < 32 for c in scope_filename)):
        raise ValueError("Choose a local chapter scope JSON.")
    if not _EXPORT_SLOT.acquire(blocking=False):
        raise CleanerPreviewBusy("A reviewed cleaner export is already in progress.")
    try:
        scope = scope_stream.read(MAX_MANIFEST + 1)
        if type(scope) is not bytes or not 0 < len(scope) <= MAX_MANIFEST:
            raise ValueError("Chapter scope exceeds the local declaration limit.")
        report, draft = verify_uploaded_cleaner(stream, filename, **receipt)
        if report.get("truncated") is not False or report["source_sha256"] == report["draft_utf8_sha256"]:
            raise ValueError("A complete, changed cleaner preview must be explicitly reviewed.")
        with TemporaryDirectory(prefix="abf-reviewed-cleaner-export-") as scratch:
            path = Path(scratch) / "edition.epub"
            count = render_reviewed_cleaner_epub(
                draft, scope, path, title=title, author=author, style=style, language=language,
            )
            with path.open("rb") as edition:
                payload = edition.read(WEB_CLEANER_EPUB_LIMIT + 1)
            if not 0 < len(payload) <= WEB_CLEANER_EPUB_LIMIT:
                raise ValueError("Reviewed EPUB exceeds the Web download limit.")
        return payload, {"source_sha256": report["source_sha256"], "draft_sha256": report["draft_utf8_sha256"],
                         "scope_sha256": sha256(scope).hexdigest(), "epub_sha256": sha256(payload).hexdigest(),
                         "chapter_count": count}
    finally:
        _EXPORT_SLOT.release()
