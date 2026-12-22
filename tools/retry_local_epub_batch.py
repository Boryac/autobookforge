"""Preview and explicitly retry failed jobs from one exact local batch receipt."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from archive_epub_delivery import _digest, _local
from check_publisher_asset import unique_fields
from editorial_proposal import read_bounded
from plan_batch_retry import ID, ordinary_directory
from run_local_epub_batch import (_EPUB, _JOB_FIELDS, _RECEIPT, _SOURCE, _TOTAL_EPUB,
                                  _TOTAL_SOURCE, _canonical, _hash, _job, _run, _source_snapshot)

_SCHEMA = "autobookforge.local-epub-batch-retry.v1"
_PREVIEW_KEYS = {"schema","plan_sha256","batch_id","destination","source_root","job_count","jobs",
                 "mode","source_bytes","publication_approved"}
_EXECUTION_KEYS = {"accept","state","retained_output_bytes","results","automatic_retry"}
_GENERATED = {"id","status","output","output_sha256","output_bytes","spine_items"}


def _absent(path):
    try:
        path.lstat()
    except FileNotFoundError:
        return
    raise FileExistsError("A non-overwrite destination or original job artifact already exists.")


def _rows(value,selected,source_root,output_root):
    if (not isinstance(value,dict) or value.keys()!=_PREVIEW_KEYS|_EXECUTION_KEYS
            or value["schema"]!=_RECEIPT or value["state"]!="incomplete"
            or value["publication_approved"] is not False or value["automatic_retry"] is not False
            or value["mode"]!="offline_sequential_epub_no_cover_no_fonts_no_llm"
            or not isinstance(value["batch_id"],str) or not ID.fullmatch(value["batch_id"])
            or not isinstance(value["jobs"],list) or not 2<=len(value["jobs"])<=4
            or type(value["job_count"]) is not int or value["job_count"]!=len(value["jobs"])
            or not isinstance(value["results"],list) or len(value["results"])!=len(value["jobs"])):
        raise ValueError("Use one exact incomplete execution receipt from the standard batch.")
    if not isinstance(value["plan_sha256"],str):
        raise ValueError("Unexpected prior plan pin.")
    _digest(value["plan_sha256"])
    approved={key:value[key] for key in _PREVIEW_KEYS}
    if value["accept"]!=_hash(_canonical(approved)):
        raise ValueError("The prior preview and execution receipt are inconsistent.")
    initial=output_root/("batch-"+value["batch_id"])
    if value["source_root"]!=str(source_root) or value["destination"]!=str(initial):
        raise ValueError("Choose the exact original source and output roots.")
    ordinary_directory(initial)
    gathered,ids,sources=[],set(),set()
    prior_input_bytes=prior_output_bytes=0
    for saved,result in zip(value["jobs"],value["results"]):
        if (not isinstance(saved,dict) or saved.keys()!=_JOB_FIELDS|{"output","source_bytes"}
                or type(saved["source_bytes"]) is not int or not 1<=saved["source_bytes"]<=_SOURCE
                or not isinstance(result,dict)):
            raise ValueError("Malformed original job receipt.")
        row={key:saved[key] for key in _JOB_FIELDS}
        _job(row,ids,sources)
        key=row["id"]
        expected_name="book-"+key+".epub"
        status=result.get("status")
        if saved["output"]!=expected_name or result.get("id")!=key:
            raise ValueError("Job order or path differs from the prior batch.")
        prior_input_bytes+=saved["source_bytes"]
        if status=="generated":
            if (result.keys()!=_GENERATED or result["output"]!=expected_name or
                    type(result["spine_items"]) is not int or not 1<=result["spine_items"]<=256 or
                    type(result["output_bytes"]) is not int or not 1<=result["output_bytes"]<=_EPUB or
                    not isinstance(result["output_sha256"],str)):
                raise ValueError("Malformed successful job receipt.")
            _digest(result["output_sha256"])
            prior_output_bytes+=result["output_bytes"]
            if prior_output_bytes>_TOTAL_EPUB:
                raise ValueError("Prior retained output exceeds the batch budget.")
            # A receipt status is not evidence that this exact sibling still
            # exists. Verify before preview or execution; never rewrite it.
            try:
                retained=read_bounded(initial/expected_name,result["output_bytes"])
            except (OSError,ValueError):
                raise ValueError("Could not verify a retained successful EPUB.") from None
            if len(retained)!=result["output_bytes"] or _hash(retained)!=result["output_sha256"]:
                raise ValueError("Could not verify a retained successful EPUB.")
        elif status not in ("hold_job_failed","not_started_output_budget") or result.keys()!={"id","status"}:
            raise ValueError("Malformed held job receipt.")
        if key not in selected:
            continue
        if status!="hold_job_failed":
            raise ValueError("Only an individually failed job can be retried.")
        _absent(initial/expected_name)
        data=_source_snapshot(row,source_root)
        if len(data)!=saved["source_bytes"]:
            raise ValueError("A failed job did not retain the same exact input.")
        gathered.append((row,data))
    if (len(gathered)!=len(selected) or type(value["source_bytes"]) is not int
            or prior_input_bytes!=value["source_bytes"] or prior_input_bytes>_TOTAL_SOURCE
            or type(value["retained_output_bytes"]) is not int or prior_output_bytes!=value["retained_output_bytes"]
            or prior_output_bytes>_TOTAL_EPUB):
        raise ValueError("Selected jobs or receipt budgets are inconsistent.")
    return gathered


def retry(receipt,source_root,output_root,sha,selected,*,accept=None):
    ordinary_directory(source_root)
    ordinary_directory(output_root)
    if (not isinstance(selected,(list,tuple)) or not 1<=len(selected)<=4 or
            not all(isinstance(key,str) and ID.fullmatch(key) for key in selected) or len(set(selected))!=len(selected)):
        raise ValueError("Choose 1–4 distinct explicit failed job IDs.")
    raw=read_bounded(_local(receipt),32*1024)
    if _hash(raw)!=_digest(sha):
        raise ValueError("Prior receipt bytes changed.")
    value=json.loads(raw.decode("utf-8"),object_pairs_hook=unique_fields)
    staged=_rows(value,set(selected),source_root,output_root)
    dest=output_root/("retry-"+value["batch_id"])
    _absent(dest)
    preview={"schema":_SCHEMA,"prior_receipt_sha256":sha,"prior_plan_sha256":value["plan_sha256"],
             "prior_batch_id":value["batch_id"],"source_root":str(source_root),"destination":str(dest),
             "jobs":[{**row,"source_bytes":len(data),"output":"book-"+row["id"]+".epub"} for row,data in staged],
             "publication_approved":False}
    preview["accept"]=_hash(_canonical(preview))
    if accept is None:
        return {**preview,"state":"preview","jobs_started":0}
    if accept!=preview["accept"]:
        raise ValueError("Retry choices, source or destination changed; preview again.")
    return _run(preview,dest,staged)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipt",type=Path)
    parser.add_argument("source_root",type=Path)
    parser.add_argument("output_root",type=Path)
    parser.add_argument("--sha256",required=True)
    parser.add_argument("--job",required=True,action="append",dest="selected")
    parser.add_argument("--accept")
    args=parser.parse_args()
    try:
        report=retry(args.receipt,args.source_root,args.output_root,args.sha256,args.selected,accept=args.accept)
    except (OSError,ValueError,RecursionError):
        print('{"state":"not_started","publication_approved":false}')
        return 2
    print(json.dumps(report,ensure_ascii=True))
    return 1 if report["state"]=="incomplete" else 0


if __name__=="__main__":
    raise SystemExit(main())
