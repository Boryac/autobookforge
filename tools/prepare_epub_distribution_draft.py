"""Prepare a local author-declared distribution draft for one exact EPUB."""
from __future__ import annotations

import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
from zipfile import BadZipFile

from archive_epub_delivery import _local, _write_new, verify_epub
from editorial_proposal import read_bounded
from prepare_epub_review_excerpt import _literal, _unique
from autobookforge.api.artifact_isbn import isbn13, review_epub_isbn

_INPUT_SCHEMA = "autobookforge.epub-distribution-declaration.v1"
_SCHEMA = "autobookforge.epub-local-distribution-draft.v1"
_MINOR_PLACES = {"CNY":2,"USD":2,"EUR":2,"GBP":2,"HKD":2,"TWD":2,"CAD":2,"AUD":2,"JPY":0,"KRW":0}


def _canonical(data):
    return json.dumps(data,ensure_ascii=False,sort_keys=True,separators=(",",":")).encode("utf-8")


def _declaration(path: Path) -> dict:
    data=json.loads(read_bounded(_local(path),8192).decode("utf-8"),object_pairs_hook=_unique)
    keys={"schema","public_title","publisher_label","channel_label","expected_isbn13","price"}
    if (not isinstance(data,dict) or data.keys()!=keys or data["schema"]!=_INPUT_SCHEMA
        or not all(_literal(data[k],160) for k in ("public_title","publisher_label","channel_label"))):
        raise ValueError("Use explicit public title, publisher label and channel label.")
    expected=isbn13(data["expected_isbn13"])
    price=data["price"]
    if (not isinstance(price,dict) or price.keys()!={"currency","amount"} or not isinstance(price["currency"],str)
        or price["currency"] not in _MINOR_PLACES or not isinstance(price["amount"],str)):
        raise ValueError("Use an explicitly supported currency and decimal amount text.")
    places=_MINOR_PLACES[price["currency"]]
    fraction=r"\.[0-9]{"+str(places)+r"}" if places else ""
    if not re.fullmatch(r"(?:0|[1-9][0-9]{0,5})"+fraction,price["amount"]):
        raise ValueError("Amount must be a canonical nonnegative decimal within local precision and size limits.")
    return {"public_title":data["public_title"],"publisher_label":data["publisher_label"],
            "channel_label":data["channel_label"],"isbn13":expected,"price":dict(price)}


def _prepare(source: Path,declaration: Path,digest: str) -> dict:
    declared=_declaration(declaration)
    payload=verify_epub(source,digest)
    check=review_epub_isbn(payload,digest,declared["isbn13"])
    if check["state"]!="match":
        raise ValueError("The exact EPUB must declare one matching ISBN-13.")
    plan={"schema":_SCHEMA,"distribution_status":"draft_not_submitted","artifact_sha256":digest,
          "artifact_bytes":len(payload),"package_isbn_status":"match",**declared}
    return dict(plan,accept=sha256(_canonical(plan)).hexdigest())


def preview(source: Path,declaration: Path,digest: str) -> dict:
    return dict(_prepare(source,declaration,digest),state="preview")


def create_draft(source: Path,declaration: Path,digest: str,accept: str,output: Path) -> dict:
    plan=_prepare(source,declaration,digest)
    if accept!=plan["accept"]:
        raise ValueError("Explicit acceptance does not match this artifact and declaration.")
    sheet=json.dumps(plan,ensure_ascii=False,sort_keys=True,indent=2).encode("utf-8")+b"\n"
    def write(staged):
        with staged.open("xb") as file:
            file.write(sheet)
        if staged.read_bytes()!=sheet or json.loads(sheet)!=plan:
            raise ValueError("Draft metadata did not round-trip intact.")
    _write_new(output,".json",write)
    return dict(plan,state="wrote_local_draft")


def verify_draft(source: Path,declaration: Path,digest: str,accept: str,draft: Path) -> dict:
    """Recheck a previously accepted complete local document without rewriting it."""
    plan=_prepare(source,declaration,digest)
    if accept!=plan["accept"]:
        raise ValueError("Explicit prior acceptance does not match this artifact and declaration.")
    current=json.loads(read_bounded(_local(draft),8192).decode("utf-8"),object_pairs_hook=_unique)
    if _canonical(current)!=_canonical(plan):
        raise ValueError("Saved draft differs from the independently accepted declaration.")
    return {"schema":_SCHEMA,"state":"verified_local_draft","distribution_status":"draft_not_submitted",
            "artifact_sha256":digest,"artifact_bytes":plan["artifact_bytes"],"package_isbn_status":"match"}


def main() -> int:
    parser=argparse.ArgumentParser(description=__doc__)
    sub=parser.add_subparsers(dest="action",required=True)
    for action in ("preview","create","verify"):
        cli=sub.add_parser(action)
        cli.add_argument("source",type=Path)
        cli.add_argument("declaration",type=Path)
        cli.add_argument("--sha256",required=True)
        if action!="preview":
            cli.add_argument("draft" if action=="verify" else "output",type=Path)
            cli.add_argument("--accept",required=True)
    args=parser.parse_args()
    try:
        if args.action=="preview":
            result=preview(args.source,args.declaration,args.sha256)
        elif args.action=="create":
            result=create_draft(args.source,args.declaration,args.sha256,args.accept,args.output)
        else:
            result=verify_draft(args.source,args.declaration,args.sha256,args.accept,args.draft)
    except (OSError,ValueError,RuntimeError,BadZipFile,NotImplementedError):
        print(json.dumps({"state":"rejected","message":"Exact artifact, matching ISBN, supported declaration, acceptance or local draft check failed."}))
        return 1
    print(json.dumps(result,ensure_ascii=False,indent=2))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
