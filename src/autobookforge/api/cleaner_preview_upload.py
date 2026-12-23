"""Bounded, review-only adapter for the exact production TXT cleaner."""
import hmac
import json
import re
from secrets import token_bytes
from threading import BoundedSemaphore
from typing import BinaryIO

from ..core.cleaner_fidelity import MAX_SOURCE, evaluate
from ..core.cleaner_literal_whitelist import MAX_WHITELIST_BYTES, evaluate_literal_whitelist
from ..core.cleaner_selective_copy import MAX_DECISION_BYTES, materialize_selected_copy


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


def _evaluate_upload(stream: BinaryIO, filename: str | None, **options) -> tuple[bytes, dict, bytes]:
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
        return raw, report, draft
    finally:
        _SLOT.release()


def preview_uploaded_cleaner(stream: BinaryIO, filename: str | None, *, remove_ads: bool = False,
                             normalize_spaces: bool = False, smart_linebreak: bool = False,
                             paragraph_indent: bool = False) -> dict:
    raw, report, draft = _evaluate_upload(
        stream, filename, remove_ads=remove_ads, normalize_spaces=normalize_spaces,
        smart_linebreak=smart_linebreak, paragraph_indent=paragraph_indent,
    )
    return {"schema": "autobookforge.web-cleaner-preview.v1",
            "source_bytes": len(raw), "draft_bytes": len(draft), "report": report,
            "export_created": False, "llm_used": False,
            "draft_download_receipt": _download_receipt(report) if draft else None}


def preview_uploaded_literal_whitelist(
    stream: BinaryIO, filename: str | None, whitelist_stream: BinaryIO, *,
    remove_ads: bool = False, normalize_spaces: bool = False, smart_linebreak: bool = False,
    paragraph_indent: bool = False,
) -> dict:
    """Return only exact protected review metadata; no downloadable receipt or body."""
    if not _SLOT.acquire(blocking=False):
        raise CleanerPreviewBusy("A cleaner preview is already in progress.")
    try:
        declared = whitelist_stream.read(MAX_WHITELIST_BYTES + 1)
        if type(declared) is not bytes or not 0 < len(declared) <= MAX_WHITELIST_BYTES:
            raise ValueError("Literal whitelist exceeds the local declaration limit.")
        raw = stream.read(MAX_SOURCE + 1)
        report, draft = evaluate_literal_whitelist(
            raw, filename, declared, remove_ads=remove_ads, normalize_spaces=normalize_spaces,
            smart_linebreak=smart_linebreak, paragraph_indent=paragraph_indent,
        )
        return {"schema": "autobookforge.web-cleaner-protected-preview.v1",
                "source_bytes": len(raw), "draft_bytes": len(draft), "report": report,
                "export_created": False, "llm_used": False}
    finally:
        _SLOT.release()


def _verify_uploaded_snapshot(stream: BinaryIO, filename: str | None, *, source_sha256: str,
                              draft_utf8_sha256: str, download_receipt: str, remove_ads: bool = False,
                              normalize_spaces: bool = False, smart_linebreak: bool = False,
                              paragraph_indent: bool = False) -> tuple[bytes, dict, bytes]:
    signed_fields = (source_sha256, draft_utf8_sha256, download_receipt)
    if any(not isinstance(value, str) or not _DIGEST_RE.fullmatch(value) for value in signed_fields):
        raise CleanerDraftChanged("Expected current exact preview receipt.")
    raw, report, draft = _evaluate_upload(
        stream, filename, remove_ads=remove_ads, normalize_spaces=normalize_spaces,
        smart_linebreak=smart_linebreak, paragraph_indent=paragraph_indent,
    )
    if (not draft or not hmac.compare_digest(source_sha256, report["source_sha256"])
            or not hmac.compare_digest(draft_utf8_sha256, report["draft_utf8_sha256"])
            or not hmac.compare_digest(download_receipt, _download_receipt(report))):
        raise CleanerDraftChanged("Cleaner draft does not match the current preview.")
    return raw, report, draft


def verify_uploaded_cleaner(stream: BinaryIO, filename: str | None, *, source_sha256: str,
                            draft_utf8_sha256: str, download_receipt: str, remove_ads: bool = False,
                            normalize_spaces: bool = False, smart_linebreak: bool = False,
                            paragraph_indent: bool = False) -> tuple[dict, bytes]:
    _, report, draft = _verify_uploaded_snapshot(
        stream, filename, source_sha256=source_sha256, draft_utf8_sha256=draft_utf8_sha256,
        download_receipt=download_receipt, remove_ads=remove_ads, normalize_spaces=normalize_spaces,
        smart_linebreak=smart_linebreak, paragraph_indent=paragraph_indent,
    )
    return report, draft


def selected_uploaded_cleaner_copy(
    stream: BinaryIO, filename: str | None, decision_stream: BinaryIO, *, confirmed: bool, **receipt,
) -> bytes:
    """Create a new in-memory TXT copy from one signed, freshly replayed preview."""
    if confirmed is not True:
        raise ValueError("Explicit confirmation is required for a selected cleaner copy.")
    declared = decision_stream.read(MAX_DECISION_BYTES + 1)
    if type(declared) is not bytes or not 0 < len(declared) <= MAX_DECISION_BYTES:
        raise ValueError("Cleaner decision JSON exceeds the local declaration limit.")
    raw, report, draft = _verify_uploaded_snapshot(stream, filename, **receipt)
    return materialize_selected_copy(raw, report, draft, declared, confirmed=confirmed)


def download_uploaded_cleaner(stream: BinaryIO, filename: str | None, **receipt) -> bytes:
    return verify_uploaded_cleaner(stream, filename, **receipt)[1]
