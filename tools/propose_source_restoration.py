"""Source-backed exact restoration proposal; never reconstruct or overwrite manuscript."""
import argparse
from hashlib import sha256
import json
from pathlib import Path

from check_asset_print_quality import _safe_local
from editorial_proposal import check_pair, make_proposal, encode_proposal, read_bounded, write_new
from prepare_registered_figure import KEY
from check_publisher_asset import unique_fields

SCHEMA="autobookforge.author-source-restoration.v1"
MAX_SOURCE=512*1024
MAX_PLAN=16*1024
BASELINE="keep-baseline"


def h(raw):
    return sha256(raw).hexdigest()


def encode(obj):
    return (json.dumps(obj,ensure_ascii=True,sort_keys=True,indent=2)+"\n").encode()


def paragraphs(raw):
    if not raw or len(raw)>MAX_SOURCE or b"\x00" in raw or b"\r" in raw.replace(b"\r\n",b""):
        raise ValueError("need bounded UTF-8 LF/CRLF source")
    return [row.removesuffix("\r") for row in raw.decode("utf-8-sig").split("\n")
            if row.removesuffix("\r").strip(" \t\u3000")]


def line(value):
    return (isinstance(value,str) and 0<len(value)<=80 and value.strip()==value
            and len(value.splitlines())==1 and all(ord(c)>=32 for c in value))


def verify(working,reference,plan_raw):
    if len(plan_raw)>MAX_PLAN:
        raise ValueError("source restoration plan exceeds bound")
    current,archive=paragraphs(working),paragraphs(reference)
    plan=json.loads(plan_raw.decode("utf8"),object_pairs_hook=unique_fields)
    if (not isinstance(plan,dict) or plan.keys()!={"schema","source_sha256","reference_sha256","rows"}
            or plan["schema"]!=SCHEMA or plan["source_sha256"]!=h(working) or plan["reference_sha256"]!=h(reference)
            or not isinstance(plan["rows"],list) or not 1<=len(plan["rows"])<=8):
        raise ValueError("author plan must bind the exact current and reference manuscript bytes")
    allowed={}
    for r in plan["rows"]:
        if (not isinstance(r,dict) or r.keys()!={"id","source_paragraph","reference_paragraph","before","reference_text","left","right"}
                or not isinstance(r["id"],str) or not KEY.fullmatch(r["id"]) or r["id"]==BASELINE or r["id"] in allowed
                or type(r["source_paragraph"]) is not int or not 1<=r["source_paragraph"]<=len(current)
                or type(r["reference_paragraph"]) is not int or not 1<=r["reference_paragraph"]<=len(archive)
                or not line(r["left"]) or not line(r["right"])
                or not isinstance(r["before"],str) or not isinstance(r["reference_text"],str)):
            raise ValueError("need explicit distinct ID, exact paragraphs, literals and bounded author context")
        check_pair(r["before"],r["reference_text"])
        source_line,ref_line=current[r["source_paragraph"]-1],archive[r["reference_paragraph"]-1]
        before=r["left"]+r["before"]+r["right"]
        after=r["left"]+r["reference_text"]+r["right"]
        if (source_line.find(before)<0 or source_line.find(before,source_line.find(before)+1)>=0
                or ref_line.find(after)<0 or ref_line.find(after,ref_line.find(after)+1)>=0):
            raise ValueError("both exact author-pinned surrounding text selections must match uniquely")
        proposal,_=make_proposal(working,start=r["source_paragraph"],end=r["source_paragraph"],
                                 original=r["before"],replacement=r["reference_text"])
        allowed[r["id"]]=encode_proposal(proposal)
    return allowed


def review(working,reference,plan_raw):
    allowed=verify(working,reference,plan_raw)
    return {"schema":"autobookforge.source-restoration-review.v1","source_sha256":h(working),
            "reference_sha256":h(reference),"plan_sha256":h(plan_raw),"verified_ids":list(allowed),
            "reference_authenticity_verified":False,"publication_approved":False,"source_edited":False}


def propose(working,reference,plan_raw,suggestion):
    allowed=verify(working,reference,plan_raw)
    if len(suggestion)>1024:
        raise ValueError("candidate choice exceeds bound")
    selected=json.loads(suggestion.decode("utf8"),object_pairs_hook=unique_fields)
    if (not isinstance(selected,dict) or selected.keys()!={"candidate_id"} or not isinstance(selected["candidate_id"],str)
            or selected["candidate_id"] not in {*allowed,BASELINE}):
        raise ValueError("choose only exact author-approved candidate ID or keep-baseline")
    return None if selected["candidate_id"]==BASELINE else allowed[selected["candidate_id"]]


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    subs=parser.add_subparsers(dest="action",required=True)
    for action in ("review","propose"):
        sub=subs.add_parser(action)
        for path in ("source","reference","plan"):
            sub.add_argument(path,type=Path)
        if action=="propose":
            sub.add_argument("choice",type=Path)
        sub.add_argument("output",type=Path)
    a=parser.parse_args()
    try:
        for path in (a.source,a.reference,a.plan,a.output):
            _safe_local(path)
        if a.source.suffix.lower()!=".txt" or a.reference.suffix.lower()!=".txt" or a.plan.suffix.lower()!=".json" or a.output.suffix.lower()!=".json":
            raise ValueError("choose local TXT sources and fresh JSON records")
        working,reference,plan=read_bounded(a.source,MAX_SOURCE),read_bounded(a.reference,MAX_SOURCE),read_bounded(a.plan,MAX_PLAN)
        if a.action=="review":
            output=encode(review(working,reference,plan))
        else:
            _safe_local(a.choice)
            output=propose(working,reference,plan,read_bounded(a.choice,1024))
        if output is not None:
            write_new(a.output,output)
        else:
            print("Baseline retained; no proposal written.")
    except (OSError,ValueError,RecursionError) as error:
        parser.error(str(error))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
