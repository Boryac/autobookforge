"""Review HTML-derived TXT with exact protected rows; accept only a new pinned copy."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import os

from autobookforge.core.cleaner_fidelity import MAX_SOURCE, evaluate_protected
from editorial_proposal import read_bounded, write_new
from extract_saved_html import MAX_HTML_BYTES, extract_html_with_protected_rows
from check_publisher_asset import unique_fields

MAX_SIDECAR = 128 * 1024
MAX_REPORT = 256 * 1024
DECISION_SCHEMA = "autobookforge.html-cleaner-decision.v1"


def h(data):
    return sha256(data).hexdigest()


def encode(value):
    return (json.dumps(value, ensure_ascii=True, sort_keys=True, indent=2)+"\n").encode("ascii")


def load(data):
    return json.loads(data.decode("utf8"), object_pairs_hook=unique_fields)


def evaluate_html(html_bytes, txt_bytes, sidecar_bytes, basename, html_sha, options):
    if h(html_bytes) != html_sha:
        raise ValueError("HTML source does not match independently confirmed SHA-256")
    candidate, exact = extract_html_with_protected_rows(html_bytes)
    if candidate.encode("utf8") != txt_bytes or exact != load(sidecar_bytes):
        raise ValueError("HTML extraction TXT or protected rows no longer exactly match")
    rows = frozenset(row-1 for item in exact["ranges"]
                     for row in range(item["start_row"],item["end_row"]+1))
    if not rows:
        raise ValueError("no HTML literal ranges; use ordinary cleaner review")
    report, output = evaluate_protected(txt_bytes, basename, rows, **options)
    result = {"schema":"autobookforge.html-cleaner-review.v1",
              "html_sha256":html_sha,"txt_sha256":h(txt_bytes),"sidecar_sha256":h(sidecar_bytes),
              "draft_utf8_sha256":h(output),"protected_source_rows":len(rows),
              "fidelity":report,"publication_approved":False}
    payload=encode(result)
    if len(payload)>MAX_REPORT:
        raise ValueError("protected review exceeds report budget")
    return payload, output


def admitted_paths(html, txt, sidecar):
    if html.suffix.lower() not in (".html",".htm") or txt.suffix.lower()!=".txt" or sidecar.suffix.lower()!=".json":
        raise ValueError("choose local HTML, exact extracted TXT and protected-row JSON")
    return (read_bounded(html,MAX_HTML_BYTES),read_bounded(txt,MAX_SOURCE),read_bounded(sidecar,MAX_SIDECAR))


def preview(args):
    if (args.report.suffix.lower()!=".json" or args.candidate.suffix.lower()!=".txt"
            or os.path.lexists(args.report) or os.path.lexists(args.candidate)):
        raise ValueError("choose fresh report JSON and unapproved candidate TXT paths")
    html, txt, sidecar=admitted_paths(args.html,args.txt,args.sidecar)
    options=dict(remove_ads=args.profile=="with-ad-rules",normalize_spaces=args.normalize_spaces,
                 smart_linebreak=args.smart_linebreak,paragraph_indent=args.paragraph_indent)
    report, candidate=evaluate_html(html,txt,sidecar,args.txt.name,args.html_sha256,options)
    write_new(args.report,report)
    write_new(args.candidate,candidate)
    print(json.dumps({"state":"unapproved_candidate_written","report_sha256":h(report),
                      "candidate_sha256":h(candidate),"publication_approved":False}))


def accept(args):
    if args.output.suffix.lower()!=".txt" or os.path.lexists(args.output):
        raise ValueError("choose a fresh accepted TXT output")
    html, txt, sidecar=admitted_paths(args.html,args.txt,args.sidecar)
    report_raw=read_bounded(args.report,MAX_REPORT)
    observed=load(report_raw)
    candidate=read_bounded(args.candidate,MAX_SOURCE*2)
    decision=load(read_bounded(args.decision,4096))
    expected={"schema":DECISION_SCHEMA,"decision":"accept","html_sha256":h(html),
              "txt_sha256":h(txt),"review_sha256":h(report_raw),"candidate_sha256":h(candidate)}
    if decision!=expected or observed.get("schema")!="autobookforge.html-cleaner-review.v1":
        raise ValueError("explicit decision must bind every exact reviewed source and candidate")
    fidelity=observed.get("fidelity",{})
    options=fidelity.get("options",{})
    keys={"remove_ads","normalize_spaces","smart_linebreak","paragraph_indent"}
    if set(options)!=keys or any(type(x) is not bool for x in options.values()) or fidelity.get("truncated") is not False:
        raise ValueError("incomplete or malformed review")
    actual_report,actual_candidate=evaluate_html(html,txt,sidecar,args.txt.name,decision["html_sha256"],options)
    if actual_report!=report_raw or actual_candidate!=candidate:
        raise ValueError("source, sidecar or reviewed candidate changed")
    write_new(args.output,actual_candidate)
    print(json.dumps({"state":"author_accepted_detached_candidate","output_sha256":h(actual_candidate),
                      "publication_approved":False}))


def main():
    p=argparse.ArgumentParser(description=__doc__)
    sub=p.add_subparsers(dest="action",required=True)
    for name,handler in (("preview",preview),("accept",accept)):
        q=sub.add_parser(name)
        for arg in ("html","txt","sidecar","report","candidate"):
            q.add_argument(arg,type=Path)
        q.set_defaults(handler=handler)
        if name=="preview":
            q.add_argument("--html-sha256",required=True)
            q.add_argument("--profile",choices=("no-ad-rules","with-ad-rules"),required=True)
            q.add_argument("--normalize-spaces",action="store_true")
            q.add_argument("--smart-linebreak",action="store_true")
            q.add_argument("--paragraph-indent",action="store_true")
        else:
            q.add_argument("decision",type=Path)
            q.add_argument("output",type=Path)
    a=p.parse_args()
    try:
        a.handler(a)
    except (OSError,ValueError,TypeError,KeyError,AttributeError,RecursionError) as exc:
        p.exit(1,f"Protected HTML cleaner refused: {exc}\n")


if __name__=="__main__":
    main()
