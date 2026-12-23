"""Aggregate per-request limits on the explicitly supported multipart uploads."""
from __future__ import annotations

import re

from .artifact_receipt import EPUB_RECEIPT_LIMIT
from .artifact_review import REVIEW_CARD_LIMIT
from .upload_storage import WEB_SOURCE_LIMIT_BYTES

_UPLOAD_BYTES = WEB_SOURCE_LIMIT_BYTES + 256 * 1024
_FIXED_PREFLIGHT_BYTES = 12 * 1024 * 1024 + 256 * 1024
_COMPARE_BYTES = EPUB_RECEIPT_LIMIT + 64 * 1024
_REVIEW_BYTES = 2 * REVIEW_CARD_LIMIT + 16 * 1024
_JOB_ROUTE = re.compile(r"/api/jobs/[^/]+/(artifact-compare|artifact-compare-spines|artifact-compare-chapters|artifact-compare-anchor|artifact-review-response)\Z")
_TOO_LARGE = '{"detail":"上传请求体超过此接口的大小限制。"}'.encode("utf-8")
_INVALID_LENGTH = '{"detail":"请求体长度标头无效。"}'.encode("utf-8")


def _path_limit(path):
    path = path.rstrip("/")
    if path in {
        "/api/upload", "/api/cleaner-preview", "/api/cleaner-preview/protected",
        "/api/cleaner-preview/protected/draft", "/api/cleaner-preview/draft",
        "/api/cleaner-preview/selected-copy", "/api/cleaner-preview/epub",
    }:
        return _UPLOAD_BYTES
    if path == "/api/fixed-layout-preflight":
        return _FIXED_PREFLIGHT_BYTES
    match = _JOB_ROUTE.fullmatch(path)
    if match:
        return _REVIEW_BYTES if match[1] == "artifact-review-response" else _COMPARE_BYTES
    return None


def request_body_limit(scope):
    if scope["type"] != "http" or scope.get("method") != "POST":
        return None
    path = scope.get("path", "")
    root = scope.get("root_path", "").rstrip("/")
    direct = _path_limit(path)
    # Cover both server forms: path already relative to a mount/root, or
    # including that root as a complete path segment.
    if root and path.startswith(root + "/"):
        relative = _path_limit(path[len(root):])
        if relative is not None:
            return min(direct, relative) if direct is not None else relative
    return direct


async def _json_error(send, status, data):
    await send({"type":"http.response.start","status":status,
                "headers":[(b"content-type",b"application/json"),(b"content-length",str(len(data)).encode("ascii"))]})
    await send({"type":"http.response.body","body":data})


def _declared_length_status(headers, limit):
    length = None
    for key,value in headers:
        if key.lower() != b"content-length":
            continue
        if length is not None:
            return 400
        value = value.strip(b" \t")
        if not value or not value.isdigit():
            return 400
        length = value.lstrip(b"0") or b"0"
    if length is not None:
        limit_ascii = str(limit).encode("ascii")
        if (len(length),length) > (len(limit_ascii),limit_ascii):
            return 413
    return None


class UploadBodyAdmission:
    """ASGI receive gate, with a parser-native exception supplied by main."""

    def __init__(self, app, *, overflow_error=ValueError):
        self.app = app
        self.overflow_error = overflow_error

    async def __call__(self, scope, receive, send):
        limit = request_body_limit(scope)
        if limit is None:
            return await self.app(scope,receive,send)
        declared = _declared_length_status(scope.get("headers",()),limit)
        if declared == 400:
            return await _json_error(send,400,_INVALID_LENGTH)
        if declared == 413:
            return await _json_error(send,413,_TOO_LARGE)
        seen = 0
        rejected = None
        started = False

        async def counted_receive():
            nonlocal seen,rejected
            if rejected is not None:
                raise rejected
            event = await receive()
            if event["type"] == "http.request":
                seen += len(event.get("body",b""))
                if seen > limit:
                    # Do not pass the overflowing event (or request remainder)
                    # to Starlette. Its parser exception closes partial files.
                    rejected = self.overflow_error("Upload request body exceeds its limit.")
                    raise rejected
            return event

        async def guarded_send(event):
            nonlocal started
            if rejected is not None:
                return
            if event["type"] == "http.response.start":
                started = True
            await send(event)

        try:
            await self.app(scope,counted_receive,guarded_send)
        except Exception:
            if rejected is None or started:
                raise
            # The parser may raise our sentinel directly or translate it.
        if rejected is not None:
            if started:
                # Never attempt a second status line. Upload routes normally
                # consume the form before sending a response.
                raise rejected
            return await _json_error(send,413,_TOO_LARGE)
