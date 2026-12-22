"""Consolidate one exact offline EPUB review round without approving or writing files."""
from __future__ import annotations

import argparse
from collections import Counter
import json
from pathlib import Path
from zipfile import BadZipFile

from archive_epub_delivery import _local, verify_epub
from editorial_proposal import read_bounded
from autobookforge.api.artifact_review import (
    REVIEW_CARD_LIMIT, parse_review_request, validate_review_response,
)

_SCHEMA = "autobookforge.epub-review-round-summary.v1"
_MAX_CARDS = 16


def consolidate(epub: Path, request_path: Path, responses: list[Path]) -> dict:
    fixed={"schema":_SCHEMA,"state":"hold","publication_approved":False,
           "verified_artifact":False,"reviewer_identity_verified":False,"cards":[]}
    if not 1 <= len(responses) <= _MAX_CARDS:
        return dict(fixed,reasons=["invalid_card_count"])
    try:
        request_raw=read_bounded(_local(request_path),REVIEW_CARD_LIMIT)
        request=parse_review_request(request_raw)
    except (OSError,ValueError):
        return dict(fixed,reasons=["invalid_request"])
    summary=dict(fixed,request_id=request["request_id"],scope=request["scope"],
                 epub_sha256=request["epub_sha256"],epub_bytes=request["epub_bytes"])
    try:
        payload=verify_epub(epub,request["epub_sha256"])
        if len(payload)!=request["epub_bytes"]:
            return dict(summary,reasons=["request_artifact_mismatch"])
    except (OSError,ValueError,RuntimeError,BadZipFile,NotImplementedError):
        return dict(summary,reasons=["request_artifact_mismatch"])

    summary["verified_artifact"]=True
    seen=set()
    issues=Counter()
    decisions=Counter()
    reasons=set()
    for ordinal,path in enumerate(responses,1):
        marker={"input_ordinal":ordinal}
        try:
            raw=read_bounded(_local(path),REVIEW_CARD_LIMIT)
            card=validate_review_response(raw,request_raw,payload,request["epub_sha256"])
        except (OSError,ValueError):
            marker["state"]="invalid_or_stale"
            reasons.add("invalid_or_stale_card")
        else:
            decision=card["decision"]
            categories=tuple(sorted(card["issues"]))
            signature=(decision,categories)
            if signature in seen:
                marker["state"]="duplicate_recommendation_card"
                reasons.add("duplicate_recommendation_card")
            else:
                seen.add(signature)
                marker.update(state="recommendation",decision=decision,issues=list(categories))
                decisions[decision]+=1
                issues.update(categories)
        summary["cards"].append(marker)

    if not seen:
        reasons.add("no_current_recommendation")
    if decisions["revise"]:
        reasons.add("revision_suggested")
    if decisions["unable_to_review"]:
        reasons.add("review_incomplete")
    if decisions["no_issue_observed"] and decisions["revise"]:
        reasons.add("mixed_recommendations")
    return dict(summary,state="hold" if reasons else "reported_only",reasons=sorted(reasons),
                unique_recommendation_card_count=len(seen),recommendation_card_counts=dict(sorted(decisions.items())),
                issue_card_counts=dict(sorted(issues.items())))


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("epub",type=Path)
    parser.add_argument("request",type=Path)
    parser.add_argument("responses",type=Path,nargs="+")
    args=parser.parse_args()
    report=consolidate(args.epub,args.request,args.responses)
    print(json.dumps(report,ensure_ascii=False,indent=2))
    return 0 if report["state"]=="reported_only" else 2


if __name__=="__main__":
    raise SystemExit(main())
