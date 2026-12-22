"""Source-pinned author-declared literal rows: review a new TXT, never edit original."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import re
from autobookforge.core.cleaner_fidelity import MAX_SOURCE, MAX_LINES, evaluate_protected
from editorial_proposal import read_bounded, write_new
from check_publisher_asset import unique_fields

SCOPE="autobookforge.author-protected-txt.v1"
SCHEMA="autobookforge.author-protected-cleaner-review.v1"
DECISION="autobookforge.author-protected-cleaner-decision.v1"
MAX_SCOPE=32*1024
MAX_REPORT=256*1024
KINDS={"poetry","dialogue","script","code","formula","verbatim","citation","copyright"}


def h(value):
    return sha256(value).hexdigest()


def load(value):
    return json.loads(value.decode("utf8"),object_pairs_hook=unique_fields)


def encode(value):
    return (json.dumps(value,ensure_ascii=True,sort_keys=True,indent=2)+"\n").encode("ascii")


def evaluate_author(raw,scope_raw,basename,options):
    scope=load(scope_raw)
    if (type(scope) is not dict or set(scope)!={"schema","source_sha256","ranges"}
            or scope["schema"]!=SCOPE or scope["source_sha256"]!=h(raw)
            or type(scope["ranges"]) is not list or not 1<=len(scope["ranges"])<=256):
        raise ValueError("exact author-protected scope tied to this source required")
    # Consume precisely one transport UTF-8 signature. The projection retains
    # an authored second FEFF, and the independent outer receipt pins raw bytes.
    content=raw.decode("utf-8-sig")
    projected=content.encode("utf8")
    lines=re.split(r"\r\n|\r|\n",content)
    if len(lines)>MAX_LINES:
        raise ValueError("use selected chapter review for this source size")
    protection=set();last=0
    for item in scope["ranges"]:
        if (type(item) is not dict or set(item)!={"start_row","end_row","kind"}
                or item["kind"] not in KINDS or type(item["start_row"]) is not int or type(item["end_row"]) is not int
                or not last<item["start_row"]<=item["end_row"]<=len(lines)):
            raise ValueError("ordered, disjoint literal author row ranges required")
        protection.update(range(item["start_row"]-1,item["end_row"]))
        last=item["end_row"]
    fidelity, projected_draft=evaluate_protected(projected,basename,frozenset(protection),**options)
    # Preserve authored initial FEFF on later UTF-8-sig intake; the transport
    # signature is tracked explicitly and not part of the mapped text.
    transport=projected_draft.startswith(b"\xef\xbb\xbf")
    draft=(b"\xef\xbb\xbf" if transport else b"")+projected_draft
    result={"schema":SCHEMA,"source_sha256":h(raw),"scope_sha256":h(scope_raw),
            "projection_sha256":h(projected),"draft_utf8_projection_sha256":h(projected_draft),
            "candidate_sha256":h(draft),"candidate_transport_bom":transport,
            "protected_source_rows":len(protection),"fidelity":fidelity,
            "publication_approved":False}
    payload=encode(result)
    if len(payload)>MAX_REPORT:
        raise ValueError("review report exceeds budget")
    return payload,draft


def paths(args):
    if args.source.suffix.lower()!=".txt" or args.scope.suffix.lower()!=".json":
        raise ValueError("choose explicit local source TXT and author JSON")
    return read_bounded(args.source,MAX_SOURCE),read_bounded(args.scope,MAX_SCOPE)


def preview(args):
    if (args.report.suffix.lower()!=".json" or args.candidate.suffix.lower()!=".txt"
            or os.path.lexists(args.report) or os.path.lexists(args.candidate)):
        raise ValueError("choose fresh report JSON and unapproved candidate TXT")
    raw,scope=paths(args)
    options=dict(remove_ads=args.profile=="with-ad-rules",normalize_spaces=args.normalize_spaces,
                 smart_linebreak=args.smart_linebreak,paragraph_indent=args.paragraph_indent)
    report,candidate=evaluate_author(raw,scope,args.source.name,options)
    write_new(args.report,report);write_new(args.candidate,candidate)
    print(json.dumps({"state":"unapproved_candidate_written","report_sha256":h(report),
                      "candidate_sha256":h(candidate),"publication_approved":False}))


def accept(args):
    if args.output.suffix.lower()!=".txt" or os.path.lexists(args.output):
        raise ValueError("choose fresh accepted TXT")
    raw,scope=paths(args);report=read_bounded(args.report,MAX_REPORT);candidate=read_bounded(args.candidate,MAX_SOURCE*2)
    prior=load(report); decision=load(read_bounded(args.decision,4096))
    expected={"schema":DECISION,"decision":"accept","source_sha256":h(raw),"scope_sha256":h(scope),
              "report_sha256":h(report),"candidate_sha256":h(candidate)}
    if decision!=expected or prior.get("schema")!=SCHEMA or prior["fidelity"]["truncated"] is not False:
        raise ValueError("complete exact author decision and reviewed candidate required")
    options=prior["fidelity"]["options"]
    if set(options)!={"remove_ads","normalize_spaces","smart_linebreak","paragraph_indent"} or any(type(v) is not bool for v in options.values()):
        raise ValueError("invalid review options")
    actual,draft=evaluate_author(raw,scope,args.source.name,options)
    if actual!=report or draft!=candidate:
        raise ValueError("exact source, scope, review or candidate changed")
    write_new(args.output,draft)
    print(json.dumps({"state":"author_accepted_detached_candidate","output_sha256":h(draft),"publication_approved":False}))


def main():
    p=argparse.ArgumentParser(description=__doc__);sub=p.add_subparsers(dest="action",required=True)
    for name,fn in (("preview",preview),("accept",accept)):
        q=sub.add_parser(name)
        for arg in ("source","scope","report","candidate"):
            q.add_argument(arg,type=Path)
        q.set_defaults(handler=fn)
        if name=="preview":
            q.add_argument("--profile",choices=("with-ad-rules","no-ad-rules"),required=True)
            q.add_argument("--normalize-spaces",action="store_true")
            q.add_argument("--smart-linebreak",action="store_true")
            q.add_argument("--paragraph-indent",action="store_true")
        else:
            q.add_argument("decision",type=Path);q.add_argument("output",type=Path)
    a=p.parse_args()
    try:a.handler(a)
    except (ValueError,OSError,TypeError,AttributeError,KeyError,RecursionError) as exc:
        p.exit(1,f"Protected TXT cleaner refused: {exc}\n")


if __name__=="__main__":main()
