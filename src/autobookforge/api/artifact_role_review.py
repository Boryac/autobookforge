"""Shareable exact local role review artifacts, not authenticated assignments."""
from base64 import b64encode
from hashlib import sha256
from io import BytesIO
import json
from zipfile import ZIP_STORED, ZipFile

from .artifact_review import ReviewCardError, make_review_requests

ROLE_ROUND_SCHEMA = "autobookforge.local-role-review-round.v1"
ROLE_BUNDLE_SCHEMA = "autobookforge.web-role-review-round-bundle.v1"
REQUIRED_ROLES = ("editorial", "proofreading", "visual")
OPTIONAL_ROLES = ("accessibility", "delivery")
_ROLE_SET = frozenset(REQUIRED_ROLES + OPTIONAL_ROLES)
_MAX_BUNDLE = 16 * 1024


def role_check(roles):
    if (not isinstance(roles, list) or not 3 <= len(roles) <= 5
            or not all(isinstance(role, str) for role in roles)
            or not set(REQUIRED_ROLES) <= set(roles) <= _ROLE_SET or len(set(roles)) != len(roles)):
        raise ReviewCardError("Include each required declared role exactly once.")


def encode_role_round(value):
    """Common CLI and Web bytes; hashes never rely on JSON key order."""
    return (json.dumps(value, ensure_ascii=True, sort_keys=True, indent=2)+"\n").encode("ascii")


def prepare_role_round(payload, expected_sha, roles):
    role_check(roles)
    slots = []
    files = {}
    for role, request in zip(roles, make_review_requests(payload, expected_sha, len(roles)), strict=True):
        name = f"request-{role}.json"
        raw = encode_role_round(request)
        files[name] = raw
        slots.append({"role":role, "request_file":name, "request_sha256":sha256(raw).hexdigest(),
                      "request_id":request["request_id"]})
    raw = encode_role_round({"schema":ROLE_ROUND_SCHEMA,"epub_sha256":expected_sha,
                             "epub_bytes":len(payload),"slots":slots})
    files["round.json"] = raw
    return files, sha256(raw).hexdigest()


def make_role_round_bundle(payload, expected_sha, roles):
    files, round_sha = prepare_role_round(payload, expected_sha, roles)
    files["round-sha256.txt"] = (round_sha+"\n").encode("ascii")
    sink = BytesIO()
    with ZipFile(sink,"w",compression=ZIP_STORED) as zip_file:
        for name, data in files.items():
            zip_file.writestr(name,data)
    bundle = sink.getvalue()
    if not 0 < len(bundle) <= _MAX_BUNDLE:
        raise ReviewCardError("Role review bundle exceeds its local bound.")
    return {"schema":ROLE_BUNDLE_SCHEMA,"sha256":expected_sha,"bytes":len(payload),"roles":list(roles),
            "round_sha256":round_sha,"zip_bytes":len(bundle),"zip_base64":b64encode(bundle).decode("ascii"),
            "reviewer_identity_verified":False,"publication_approved":False}
