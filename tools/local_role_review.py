"""Bounded local declared-role review round; no identity or release authority."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import stat
from zipfile import BadZipFile, ZIP_STORED, ZipFile

from archive_epub_delivery import verify_epub, create_archive, _write_new
from autobookforge.api.artifact_receipt import EPUB_RECEIPT_LIMIT
from autobookforge.api.artifact_spine import _bound_central_directory, inspect_epub_spine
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
AUDIT_SCHEMA="autobookforge.local-role-audit-bundle.v1"
AUDIT_META_LIMIT=4096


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


def _create_audit_bundle(epub,destination,receipt):
    payload=verify_epub(epub,receipt["epub_sha256"])
    raw=encode(receipt)
    if len(raw)>AUDIT_META_LIMIT:
        raise ValueError("role audit metadata exceeds its bound")
    def write(path):
        with ZipFile(path,"x",compression=ZIP_STORED) as archive:
            archive.writestr("book.epub",payload)
            archive.writestr("role-audit.json",raw)
    _write_new(destination,".zip",write)
    return {"schema":AUDIT_SCHEMA,"bytes":len(payload),"sha256":receipt["epub_sha256"],
            "audit_sha256":h(raw)}


def inspect_audit_bundle(path,expected_audit_sha256):
    path=Path(path)
    _safe_local(path)
    if not DIGEST.fullmatch(expected_audit_sha256):
        raise ValueError("expected independently retained audit digest")
    raw=read_bounded(path,EPUB_RECEIPT_LIMIT+AUDIT_META_LIMIT+4096)
    try:
        if _bound_central_directory(raw)!=2:
            raise ValueError("expected exactly two role audit members")
        with ZipFile(BytesIO(raw)) as archive:
            members=archive.infolist()
            limits={"book.epub":EPUB_RECEIPT_LIMIT,"role-audit.json":AUDIT_META_LIMIT}
            if len(members)!=2 or {entry.filename for entry in members}!=limits.keys():
                raise ValueError("unexpected role audit member inventory")
            for entry in members:
                if (entry.orig_filename!=entry.filename or entry.compress_type!=ZIP_STORED
                    or entry.flag_bits & 0x09 or stat.S_ISLNK(entry.external_attr>>16)
                    or not 0<entry.file_size<=limits[entry.filename]):
                    raise ValueError("unsupported role audit member")
            metadata=archive.read("role-audit.json")
            if h(metadata)!=expected_audit_sha256:
                raise ValueError("audit metadata does not match independently retained digest")
            receipt=json.loads(metadata.decode("utf8"),object_pairs_hook=unique_fields)
            keys={"schema","epub_sha256","round_sha256","review_sha256","decision_sha256","roles",
                  "reviewer_identity_verified","publication_approved"}
            hashes={"epub_sha256","round_sha256","review_sha256","decision_sha256"}
            def pin(value):
                return isinstance(value,str) and DIGEST.fullmatch(value) is not None
            if (not isinstance(receipt,dict) or receipt.keys()!=keys or receipt["schema"]!=AUDIT_SCHEMA
                or not all(pin(receipt[key]) for key in hashes)
                or receipt["reviewer_identity_verified"] is not False or receipt["publication_approved"] is not False
                or not isinstance(receipt["roles"],list)
                or any(not isinstance(row,dict) or row.keys()!={"role","response_sha256"}
                       or not pin(row["response_sha256"]) for row in receipt["roles"])):
                raise ValueError("invalid role audit metadata")
            role_check([row["role"] for row in receipt["roles"]])
            payload=archive.read("book.epub")
            if h(payload)!=receipt["epub_sha256"]:
                raise ValueError("role audit does not match the exact EPUB")
            inspect_epub_spine(payload,receipt["epub_sha256"])
    except (BadZipFile,RecursionError) as error:
        raise ValueError("invalid role audit bundle") from error
    return receipt|{"audit_sha256":expected_audit_sha256}


def accept_round(epub,manifest,round_sha256,decision_path,destination,*,audit_bundle=False):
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
    if audit_bundle:
        receipt={"schema":AUDIT_SCHEMA,"epub_sha256":result["epub_sha256"],"round_sha256":round_sha256,
                 "review_sha256":decision["review_sha256"],"decision_sha256":h(raw),
                 "roles":[{"role":row["role"],"response_sha256":row["response_sha256"]} for row in result["roles"]],
                 "reviewer_identity_verified":False,"publication_approved":False}
        archive=_create_audit_bundle(Path(epub),destination,receipt)
    else:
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
    accept.add_argument("--audit-bundle",action="store_true")
    audited=subs.add_parser("inspect-audit")
    audited.add_argument("bundle",type=Path)
    audited.add_argument("--audit-sha256",required=True)
    a=p.parse_args()
    try:
        if a.action=="prepare":
            result=prepare_round(a.epub,a.sha256,a.role,a.destination)
        elif a.action=="inspect":
            result=inspect_round(a.epub,a.manifest,a.round_sha256)
        elif a.action=="accept":
            result=accept_round(a.epub,a.manifest,a.round_sha256,a.decision,a.destination,audit_bundle=a.audit_bundle)
        else:
            result=inspect_audit_bundle(a.bundle,a.audit_sha256)
        print(json.dumps(result,ensure_ascii=True,indent=2))
        return 2 if result.get("state")=="hold" else 0
    except (OSError,ValueError,RuntimeError) as error:
        p.error(str(error))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
