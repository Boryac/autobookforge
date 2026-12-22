"""Prepare fresh, unapproved per-chapter TXT previews from an exact existing review."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import stat

from check_publisher_asset import unique_fields
from editorial_proposal import read_bounded, write_new
from review_cleaner_chapters import BOOK_MAX_BYTES, MAX_SELECTED, MAX_MANIFEST, inspect_selected_chapters
from approve_cleaner_chapters import MAX_REPORT_BYTES
from autobookforge.core.cleaner_fidelity import evaluate

SCHEMA="autobookforge.chapter-cleaner-preview-bundle.v1"
MAX_TOTAL=8*1024*1024


def h(data):
    return sha256(data).hexdigest()


def encode(value):
    return (json.dumps(value,ensure_ascii=True,indent=2)+"\n").encode("utf8")


def candidates(raw,scope,report_raw,basename,selected):
    if (type(selected) is not list or not 1<=len(selected)<=MAX_SELECTED
            or any(type(x) is not int or x<1 for x in selected) or len(set(selected))!=len(selected)):
        raise ValueError("explicit unique preview chapters required")
    report=json.loads(report_raw.decode("utf8"),object_pairs_hook=unique_fields)
    if type(report) is not dict or report.get("kind")!="confirmed-chapter-cleaner-review-v1":
        raise ValueError("exact selected chapter fidelity report required")
    options=report.get("options")
    if type(options) is not dict or set(options)!={"remove_ads","normalize_spaces","smart_linebreak","paragraph_indent"}:
        raise ValueError("invalid explicit review options")
    actual=inspect_selected_chapters(raw,scope,basename,report.get("selected_chapters"),**options)
    if encode(actual)!=report_raw:
        raise ValueError("report no longer matches actual current source or cleaner")
    by_id={row["chapter_ordinal"]:row for row in actual["chapters"]}
    result={}
    rows=[]
    total=0
    for ordinal in sorted(selected):
        row=by_id.get(ordinal)
        if not row or row["state"]!="reviewed" or row["fidelity_report"]["truncated"]:
            raise ValueError("selected chapter not completely reviewed; no candidate written")
        bounds=row["source"]; chunk=raw[bounds["byte_start"]:bounds["byte_end"]]
        exact,draft=evaluate(chunk,basename,**options)
        if h(chunk)!=row["source_sha256"] or h(draft)!=row["draft_utf8_sha256"] or h(encode(exact))!=row["fidelity_report_sha256"]:
            raise ValueError("chapter candidate no longer matches review")
        total+=len(draft)
        if total>MAX_TOTAL:
            raise ValueError("candidate allocation exceeds total bound")
        name=f"chapter-{ordinal:04d}-unapproved.txt"
        result[name]=draft
        rows.append({"chapter_ordinal":ordinal,"file":name,"size_bytes":len(draft),
                     "source_sha256":h(chunk),"fidelity_report_sha256":row["fidelity_report_sha256"],
                     "draft_utf8_sha256":h(draft)})
    receipt={"schema":SCHEMA,"source_sha256":h(raw),"scope_sha256":h(scope),"report_sha256":h(report_raw),
             "chapters":rows,"whole_book_reviewed":False,"publication_approved":False,
             "state":"separate_unapproved_chapter_previews"}
    return result,receipt


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("source",type=Path);p.add_argument("scope",type=Path);p.add_argument("report",type=Path)
    p.add_argument("destination",type=Path);p.add_argument("--chapter",type=int,action="append",required=True)
    a=p.parse_args()
    try:
        if a.source.suffix.lower()!=".txt" or a.scope.suffix.lower()!=".json" or a.report.suffix.lower()!=".json":
            raise ValueError("explicit TXT and JSON evidence required")
        if a.destination.as_posix().startswith("//") or a.destination.exists() or a.destination.is_symlink():
            raise ValueError("fresh ordinary local candidate directory required")
        parent=a.destination.parent.lstat()
        if not stat.S_ISDIR(parent.st_mode) or getattr(parent,"st_file_attributes",0)&stat.FILE_ATTRIBUTE_REPARSE_POINT:
            raise ValueError("fresh candidate must be under an ordinary local directory")
        original=read_bounded(a.source,BOOK_MAX_BYTES); scope=read_bounded(a.scope,MAX_MANIFEST)
        review=read_bounded(a.report,MAX_REPORT_BYTES)
        bundle,receipt=candidates(original,scope,review,a.source.name,a.chapter)
        a.destination.mkdir()
        for name,data in bundle.items():
            write_new(a.destination/name,data)
        # Receipt last. A partial directory after I/O error is not a valid bundle.
        write_new(a.destination/"receipt.json",encode(receipt))
        print(json.dumps({"state":receipt["state"],"chapters":[r["chapter_ordinal"] for r in receipt["chapters"]],
                          "receipt_sha256":h(encode(receipt)),"publication_approved":False}))
    except (OSError,ValueError,KeyError,TypeError,RecursionError) as err:
        p.exit(1,f"Chapter candidate refused: {err}\n")


if __name__=="__main__":main()
