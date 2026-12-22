"""Bounded, review-only adapter for the exact production TXT cleaner."""
import hmac
import json
import re
from secrets import token_bytes
from threading import BoundedSemaphore
from typing import BinaryIO

from ..core.cleaner_fidelity import MAX_SOURCE, evaluate


_SLOT = BoundedSemaphore(1)
_DOWNLOAD_KEY = token_bytes(32)
_DIGEST_RE = re.compile(r"[0-9a-f]{64}")


class CleanerPreviewBusy(ValueError):
    """A bounded full comparison is already in progress."""


class CleanerDraftChanged(ValueError):
    """The current input or preview receipt no longer matches the draft."""


def _download_receipt(report: dict) -> str:
    signed = {field: report[field] for field in (
        "kind", "source_sha256", "source_basename_sha256", "draft_utf8_sha256", "options",
    )}
    return hmac.digest(_DOWNLOAD_KEY, json.dumps(signed, sort_keys=True, separators=(",", ":")).encode(), "sha256").hex()


def _evaluate_upload(stream: BinaryIO, filename: str | None, **options) -> tuple[int, dict, bytes]:
    if (not isinstance(filename, str) or not 0 < len(filename) <= 160
            or not filename.lower().endswith((".txt", ".text"))
            or any(c in "/\\:" or ord(c) < 32 for c in filename)):
        raise ValueError("Choose a local TXT file with a portable name.")
    if any(type(value) is not bool for value in options.values()):
        raise ValueError("Preview options must be explicit booleans.")
    if not _SLOT.acquire(blocking=False):
        raise CleanerPreviewBusy("A cleaner preview is already in progress.")
    try:
        raw = stream.read(MAX_SOURCE + 1)
        if type(raw) is not bytes:
            raise ValueError("Expected exact uploaded UTF-8 bytes.")
        report, draft = evaluate(raw, filename, **options)
        return len(raw), report, draft
    finally:
        _SLOT.release()


def preview_uploaded_cleaner(stream: BinaryIO, filename: str | None, *, remove_ads: bool = False,
                             normalize_spaces: bool = False, smart_linebreak: bool = False,
                             paragraph_indent: bool = False) -> dict:
    size, report, draft = _evaluate_upload(
        stream, filename, remove_ads=remove_ads, normalize_spaces=normalize_spaces,
        smart_linebreak=smart_linebreak, paragraph_indent=paragraph_indent,
    )
    return {"schema": "autobookforge.web-cleaner-preview.v1",
            "source_bytes": size, "draft_bytes": len(draft), "report": report,
            "export_created": False, "llm_used": False,
            "draft_download_receipt": _download_receipt(report) if draft else None}


def verify_uploaded_cleaner(stream: BinaryIO, filename: str | None, *, source_sha256: str,
                              draft_utf8_sha256: str, download_receipt: str, remove_ads: bool = False,
                              normalize_spaces: bool = False, smart_linebreak: bool = False,
                              paragraph_indent: bool = False) -> tuple[dict, bytes]:
    signed_fields = (source_sha256, draft_utf8_sha256, download_receipt)
    if any(not isinstance(value, str) or not _DIGEST_RE.fullmatch(value) for value in signed_fields):
        raise CleanerDraftChanged("Expected current exact preview receipt.")
    _, report, draft = _evaluate_upload(
        stream, filename, remove_ads=remove_ads, normalize_spaces=normalize_spaces,
        smart_linebreak=smart_linebreak, paragraph_indent=paragraph_indent,
    )
    if (not draft or not hmac.compare_digest(source_sha256, report["source_sha256"])
            or not hmac.compare_digest(draft_utf8_sha256, report["draft_utf8_sha256"])
            or not hmac.compare_digest(download_receipt, _download_receipt(report))):
        raise CleanerDraftChanged("Cleaner draft does not match the current preview.")
    return report, draft


def download_uploaded_cleaner(stream: BinaryIO, filename: str | None, **receipt) -> bytes:
    return verify_uploaded_cleaner(stream, filename, **receipt)[1]
