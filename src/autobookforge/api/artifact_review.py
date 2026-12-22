"""Strict offline, receipt-bound review cards. These records convey no authority."""
from hashlib import sha256
import json
import re
from secrets import token_hex

from .artifact_receipt import EPUB_RECEIPT_LIMIT
from .artifact_spine import inspect_epub_spine

REVIEW_CARD_LIMIT = 4096
REQUEST_SCHEMA = "autobookforge.epub-review-request.v1"
RESPONSE_SCHEMA = "autobookforge.epub-review-response.v1"
_DECISIONS = frozenset(("no_issue_observed", "revise", "unable_to_review"))
_ISSUES = frozenset(("layout", "content", "accessibility", "links", "rights", "other"))
_COMMON = frozenset(("schema", "request_id", "epub_sha256", "epub_bytes", "scope"))


class ReviewCardError(ValueError):
    pass


def _valid_hex(value, length):
    return isinstance(value, str) and re.fullmatch("[0-9a-f]{" + str(length) + "}", value)


def _parse(raw: bytes, schema: str, keys: frozenset) -> dict:
    if not isinstance(raw, bytes) or not 0 < len(raw) <= REVIEW_CARD_LIMIT:
        raise ReviewCardError("Review card outside input limit.")

    def unique(pairs):
        data = {}
        for key, value in pairs:
            if key in data:
                raise ReviewCardError("Duplicate review card field.")
            data[key] = value
        return data

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ReviewCardError("Invalid review card JSON.") from exc
    if (not isinstance(data, dict) or data.keys() != keys or data["schema"] != schema
        or not _valid_hex(data["request_id"], 32) or not _valid_hex(data["epub_sha256"], 64)
        or type(data["epub_bytes"]) is not int or not 0 < data["epub_bytes"] <= EPUB_RECEIPT_LIMIT
        or data["scope"] != "whole_epub"):
        raise ReviewCardError("Invalid review card fields.")
    return data


def make_review_requests(payload: bytes, expected_sha256: str, count: int) -> list[dict]:
    if type(count) is not int or not 1 <= count <= 5:
        raise ReviewCardError("Too many review requests.")
    inspect_epub_spine(payload, expected_sha256)
    seen = set()
    requests = []
    for _ in range(count):
        request_id = token_hex(16)
        if request_id in seen:
            raise ReviewCardError("Distinct review request IDs required.")
        seen.add(request_id)
        requests.append({"schema": REQUEST_SCHEMA, "request_id": request_id, "epub_sha256": expected_sha256,
                         "epub_bytes": len(payload), "scope": "whole_epub"})
    return requests


def make_review_request(payload: bytes, expected_sha256: str) -> dict:
    return make_review_requests(payload, expected_sha256, 1)[0]

def parse_review_request(raw: bytes) -> dict:
    return _parse(raw, REQUEST_SCHEMA, _COMMON)


def _validate_decision(decision, issues):
    if (not isinstance(decision, str) or decision not in _DECISIONS or not isinstance(issues, list)
        or len(issues) > 5 or any(not isinstance(issue, str) or issue not in _ISSUES for issue in issues)
        or len(set(issues)) != len(issues) or (decision == "revise") != bool(issues)):
        raise ReviewCardError("Invalid review decision or issue codes.")


def _matches_payload(request: dict, payload: bytes, expected_sha256: str) -> bool:
    return (isinstance(payload, bytes) and len(payload) == request["epub_bytes"]
            and request["epub_sha256"] == expected_sha256 and sha256(payload).hexdigest() == expected_sha256)


def make_review_response(request_raw: bytes, payload: bytes, decision: str, issues: list[str]) -> dict:
    request = parse_review_request(request_raw)
    _validate_decision(decision, issues)
    if not _matches_payload(request, payload, request["epub_sha256"]):
        raise ReviewCardError("Reviewer EPUB does not match the request.")
    return dict(request, schema=RESPONSE_SCHEMA, decision=decision, issues=list(issues))


def validate_review_response(response_raw: bytes, request_raw: bytes, payload: bytes, expected_sha256: str) -> dict:
    request = parse_review_request(request_raw)
    response = _parse(response_raw, RESPONSE_SCHEMA, _COMMON | {"decision", "issues"})
    _validate_decision(response["decision"], response["issues"])
    if (not _matches_payload(request, payload, expected_sha256)
        or any(response[key] != request[key] for key in _COMMON - {"schema"})):
        raise ReviewCardError("Review response does not match this request and exact current EPUB.")
    return response
