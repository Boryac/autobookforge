"""Bounded local declared-role review round; no identity or release authority."""
import argparse
from hashlib import sha256
import json
from pathlib import Path

from archive_epub_delivery import verify_epub, create_archive
from autobookforge.api.artifact_review import (
    parse_review_request, validate_review_response, REVIEW_CARD_LIMIT,
)
from autobookforge.api.artifact_role_review import (
    ROLE_ROUND_SCHEMA as SCHEMA, REQUIRED_ROLES, OPTIONAL_ROLES, encode_role_round as encode,
    prepare_role_round, role_check,
)
from check_asset_print_quality import _safe_local
from check_publisher_asset import unique_fields
from editorial_proposal import read_bounded, write_new
from prepare_registered_figure import DIGEST,KEY

REQUIRED=set(REQUIRED_ROLES)
OPTIONAL=set(OPTIONAL_ROLES)


def h(raw):
    return sha256(raw).hexdigest()


def prepare_round(epub,expected_sha256,roles,destination):
    epub,destination=Path(epub),Path(destination)
    role_check(roles)
    _safe_local(epub); _safe_local(destination.parent/"review.json")
    if not KEY.fullmatch(destination.name) or destination.exists() or destination.is_symlink():
        raise ValueError("choose fresh ordinary adjacent local role-round directory")
    payload=verify_epub(epub,expected_sha256)
    requests,round_sha=prepare_role_round(payload,expected_sha256,roles)
    destination.mkdir()
    for name,raw in requests.items():
        write_new(destination/name,raw)
    return {"state":"awaiting_declared_role_reviews","round_sha256":round_sha,
            "epub_sha256":expected_sha256,"roles":roles,
            "reviewer_identity_verified":False,"publication_approved":False}


def inspect_round(epub,manifest_path,expected_round_sha256):
    epub,manifest_path=Path(epub),Path(manifest_path)
    _safe_local(epub); _safe_local(manifest_path)
    raw=read_bounded(manifest_path,16*1024)
    if h(raw)!=expected_round_sha256:
        raise ValueError("round manifest does not match independently retained pin")
    manifest=json.loads(raw.decode("utf8"),object_pairs_hook=unique_fields)
    if (not isinstance(manifest,dict) or manifest.keys()!={"schema","epub_sha256","epub_bytes","slots"}
            or manifest["schema"]!=SCHEMA or not isinstance(manifest["epub_sha256"],str)
            or not DIGEST.fullmatch(manifest["epub_sha256"]) or type(manifest["epub_bytes"]) is not int
            or not isinstance(manifest["slots"],list)
            or any(not isinstance(slot,dict) or slot.keys()!={"role","request_file","request_sha256","request_id"} for slot in manifest["slots"])):
        raise ValueError("malformed exact role round")
    slots=manifest["slots"]
    role_check([slot["role"] for slot in slots])
    result={"state":"hold","round_sha256":expected_round_sha256,"epub_sha256":manifest["epub_sha256"],
            "reviewer_identity_verified":False,"publication_approved":False,"roles":[]}
    payload=verify_epub(epub,manifest["epub_sha256"])
    if len(payload)!=manifest["epub_bytes"]:
        raise ValueError("exact artifact size changed")
    ids=set()
    for slot in slots:
        role=slot["role"]
        entry={"role":role,"state":"missing_or_invalid"}
        if slot["request_file"]!=f"request-{role}.json":
            raise ValueError("unexpected role request path")
        try:
            req=read_bounded(manifest_path.parent/slot["request_file"],REVIEW_CARD_LIMIT)
            ask=parse_review_request(req)
            if (h(req)!=slot["request_sha256"] or ask["request_id"]!=slot["request_id"] or ask["request_id"] in ids
                    or ask["epub_sha256"]!=manifest["epub_sha256"] or ask["epub_bytes"]!=manifest["epub_bytes"]):
                raise ValueError("role request is no longer bound")
            ids.add(ask["request_id"])
            reply=read_bounded(manifest_path.parent/f"response-{role}.json",REVIEW_CARD_LIMIT)
            card=validate_review_response(reply,req,payload,manifest["epub_sha256"])
        except (OSError,ValueError):
            pass
        else:
            entry.update(state="reported",decision=card["decision"],issues=card["issues"],response_sha256=h(reply))
        result["roles"].append(entry)
    if all(row.get("decision")=="no_issue_observed" for row in result["roles"]):
        result["state"]="ready_for_owner_review"
    return result


def accept_round(epub,manifest,round_sha256,decision_path,destination):
    decision_path,destination=Path(decision_path),Path(destination)
    _safe_local(decision_path); _safe_local(destination)
    if decision_path.suffix.lower()!=".json" or destination.suffix.lower()!=".zip":
        raise ValueError("choose explicit local owner decision JSON and new ZIP")
    raw=read_bounded(decision_path,4096)
    decision=json.loads(raw.decode("utf8"),object_pairs_hook=unique_fields)
    result=inspect_round(epub,manifest,round_sha256)
    if (not isinstance(decision,dict) or decision.keys()!={"schema","decision","round_sha256","epub_sha256","review_sha256"}
            or decision["schema"]!="autobookforge.local-role-owner-decision.v1" or decision["decision"]!="accept"
            or decision["round_sha256"]!=round_sha256 or decision["epub_sha256"]!=result["epub_sha256"]
            or decision["review_sha256"]!=h(encode(result))
            or result["state"]!="ready_for_owner_review"):
        raise ValueError("current exact declared role review and explicit bound owner accept required")
    # Actual archive writer independently reopens and re-verifies exact EPUB.
    archive=create_archive(Path(epub),destination,result["epub_sha256"])
    return {"state":"owner_accepted_local_candidate_archived","round_sha256":round_sha256,
            "review_sha256":decision["review_sha256"],"decision_sha256":h(raw),"archive":archive,
            "reviewer_identity_verified":False,"publication_approved":False}


def main():
    p=argparse.ArgumentParser(description=__doc__)
    subs=p.add_subparsers(dest="action",required=True)
    create=subs.add_parser("prepare")
    create.add_argument("epub",type=Path); create.add_argument("destination",type=Path)
    create.add_argument("--sha256",required=True); create.add_argument("--role",action="append",required=True)
    inspect=subs.add_parser("inspect")
    inspect.add_argument("epub",type=Path); inspect.add_argument("manifest",type=Path)
    inspect.add_argument("--round-sha256",required=True)
    accept=subs.add_parser("accept")
    for name in ("epub","manifest","decision","destination"):
        accept.add_argument(name,type=Path)
    accept.add_argument("--round-sha256",required=True)
    a=p.parse_args()
    try:
        if a.action=="prepare":
            result=prepare_round(a.epub,a.sha256,a.role,a.destination)
        elif a.action=="inspect":
            result=inspect_round(a.epub,a.manifest,a.round_sha256)
        else:
            result=accept_round(a.epub,a.manifest,a.round_sha256,a.decision,a.destination)
        print(json.dumps(result,ensure_ascii=True,indent=2))
        return 2 if result["state"]=="hold" else 0
    except (OSError,ValueError,RuntimeError) as error:
        p.error(str(error))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
