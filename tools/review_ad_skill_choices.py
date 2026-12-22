"""Exact local ad-line review only; no model-authorized deletion."""
import argparse
from hashlib import sha256
import json
from pathlib import Path

from autobookforge.llm.tasks.ad_filter import suspicious_lines, preview
from check_publisher_asset import unique_fields
from check_asset_print_quality import _safe_local
from editorial_proposal import read_bounded, write_new

MAX_SOURCE=128*1024
MAX_REPORT=256*1024
MAX_CANDIDATES=100
BASELINE="keep-baseline"


def h(raw):
    return sha256(raw).hexdigest()


def encode(obj):
    return (json.dumps(obj,ensure_ascii=True,sort_keys=True,indent=2)+"\n").encode()


def inspect(raw):
    if (not raw or len(raw)>MAX_SOURCE or b"\x00" in raw
            or b"\r" in raw.replace(b"\r\n",b"")):
        raise ValueError("choose bounded UTF-8 LF/CRLF source")
    source=raw.decode("utf-8-sig")
    if source.count("\n")>=12000:
        raise ValueError("source exceeds physical line scope")
    lines=source.split("\n")
    candidates=suspicious_lines(source)
    summary=preview(source)
    # Use exactly the original physical line; suspicion is not a deletion verdict.
    rows=[]
    for index,_ in candidates[:MAX_CANDIDATES]:
        raw_line=lines[index].removesuffix("\r")
        rows.append({"id":f"line-{index+1}","line":index+1,"original":raw_line,
                     "line_sha256":h(raw_line.encode("utf8"))})
    return {"schema":"autobookforge.ad-skill-review.v1","source_sha256":h(raw),
            "rule_marked_count":summary["rule_dropped"],"candidate_count":len(candidates),
            "truncated":len(candidates)>MAX_CANDIDATES,"candidates":rows,
            "source_edited":False,"deletion_approved":False,"publication_approved":False}


def select(raw,report,suggestion):
    current=inspect(raw)
    if len(report)>MAX_REPORT or report!=encode(current):
        raise ValueError("source or exact review changed")
    if len(suggestion)>1024:
        raise ValueError("choice exceeds bound")
    model=json.loads(suggestion.decode("utf8"),object_pairs_hook=unique_fields)
    if not isinstance(model,dict) or model.keys()!={"candidate_id"} or not isinstance(model["candidate_id"],str):
        raise ValueError("model may only choose exact ID or keep-baseline")
    result={"schema":"autobookforge.ad-skill-choice.v1","source_sha256":h(raw),"review_sha256":h(report),
            "suggestion_sha256":h(suggestion),"state":"baseline_retained",
            "candidate_id":model["candidate_id"],"source_edited":False,"deletion_approved":False,"publication_approved":False}
    if model["candidate_id"]==BASELINE:
        return result
    if current["truncated"]:
        raise ValueError("review has truncated candidate scope")
    chosen=next((row for row in current["candidates"] if row["id"]==model["candidate_id"]),None)
    if chosen is None:
        raise ValueError("model ID not in exact current suspicious-line review")
    result.update(state="editor_review_required",selected_line=chosen["line"],line_sha256=chosen["line_sha256"])
    return result


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    subs=parser.add_subparsers(dest="action",required=True)
    for action in ("inspect","select"):
        sub=subs.add_parser(action)
        sub.add_argument("source",type=Path)
        if action=="select":
            sub.add_argument("report",type=Path)
            sub.add_argument("suggestion",type=Path)
        sub.add_argument("output",type=Path)
    a=parser.parse_args()
    try:
        for path in (a.source,a.output):
            _safe_local(path)
        if a.source.suffix.lower()!=".txt" or a.output.suffix.lower()!=".json":
            raise ValueError("use explicit TXT and fresh JSON")
        raw=read_bounded(a.source,MAX_SOURCE)
        if a.action=="inspect":
            obj=inspect(raw)
        else:
            _safe_local(a.report); _safe_local(a.suggestion)
            obj=select(raw,read_bounded(a.report,MAX_REPORT),read_bounded(a.suggestion,1024))
        write_new(a.output,encode(obj))
    except (OSError,ValueError,RecursionError) as error:
        parser.error(str(error))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
