"""Preview and explicitly approve grouped, bounded sequential local EPUB series jobs."""
import argparse
import json
from pathlib import Path
import shutil

from archive_epub_delivery import _digest
from check_asset_print_quality import _safe_local
from check_publisher_asset import unique_fields
from editorial_proposal import read_bounded, write_new
from plan_batch_retry import ID, ordinary_directory
from run_local_epub_batch import (_job, _source_snapshot, _canonical, _hash, _PLAN,
                                  _TOTAL_SOURCE, _TOTAL_EPUB, _prepare, _run)

SCHEMA="autobookforge.local-epub-series.v1"
MAX_JOBS=16
MIN_FREE=256*1024*1024


def groups(rows):
    pending=list(rows)
    result=[]
    while pending:
        take=3 if len(pending)==5 else min(4,len(pending))
        result.append(pending[:take])
        pending=pending[take:]
    return result


def plan_series(plan,source_root,output_root,sha):
    plan,source_root,output_root=map(Path,(plan,source_root,output_root))
    _safe_local(plan)
    ordinary_directory(source_root); ordinary_directory(output_root)
    raw=read_bounded(plan,64*1024)
    if _hash(raw)!=_digest(sha):
        raise ValueError("series plan changed")
    document=json.loads(raw.decode("utf8"),object_pairs_hook=unique_fields)
    if (not isinstance(document,dict) or document.keys()!={"schema","series_id","jobs"}
            or document["schema"]!=SCHEMA or not isinstance(document["series_id"],str)
            or not ID.fullmatch(document["series_id"]) or len(document["series_id"])>24
            or not isinstance(document["jobs"],list) or not 2<=len(document["jobs"])<=MAX_JOBS):
        raise ValueError("need exact series ID and 2–16 authored local jobs")
    dest=output_root/("series-"+document["series_id"])
    if dest.exists() or dest.is_symlink():
        raise FileExistsError("series destination already exists")
    ids,sources,sizes=set(),set(),{}
    for row in document["jobs"]:
        _job(row,ids,sources)
        sizes[row["id"]]=len(_source_snapshot(row,source_root))
    sets=groups(document["jobs"])
    overview=[]
    for number,entries in enumerate(sets,1):
        size=sum(sizes[row["id"]] for row in entries)
        if not 2<=len(entries)<=4 or size>_TOTAL_SOURCE:
            raise ValueError("group exceeds exact native batch bounds; use smaller source grouping")
        overview.append({"group":number,"job_ids":[row["id"] for row in entries],"source_bytes":size})
    result={"schema":"autobookforge.local-epub-series-run.v1","plan_sha256":sha,"series_id":document["series_id"],
            "source_root":str(source_root),"destination":str(dest),"job_count":len(document["jobs"]),
            "source_bytes":sum(sizes.values()),"max_retained_epub_bytes":len(sets)*_TOTAL_EPUB,
            "groups":overview,"publication_approved":False,"llm_used":False}
    result["accept"]=_hash(_canonical(result))
    return result,dest,sets


def series(plan,source_root,output_root,sha,*,accept=None):
    preview,dest,sets=plan_series(plan,source_root,output_root,sha)
    if accept is None:
        return {**preview,"state":"preview","jobs_started":0}
    if accept!=preview["accept"]:
        raise ValueError("exact series input or approval changed; preview again")
    if shutil.disk_usage(Path(output_root)).free < MIN_FREE + preview["max_retained_epub_bytes"]:
        raise ValueError("insufficient current volume space for bounded series")
    dest.mkdir()
    receipts,retained,all_generated=[],0,True
    for i,rows in enumerate(sets,1):
        child={"schema":_PLAN,"batch_id":f"{preview['series_id']}-{i:02d}","jobs":rows}
        raw=_canonical(child)
        child_plan=dest/f"group-{i:02d}-plan.json"
        write_new(child_plan,raw)
        try:
            bound,child_dest,staged=_prepare(child_plan,Path(source_root),dest,_hash(raw))
            # Standard batch _prepare froze exact original bytes, and its
            # per-run 2 MiB/member, 6 MiB/group caps still apply.
            report=_run(bound,child_dest,staged)
        except (OSError,ValueError,RecursionError):
            all_generated=False
            receipts.append({"group":i,"state":"hold_before_run"})
            continue
        receipt_file=f"group-{i:02d}-receipt.json"
        receipt_raw=_canonical(report)
        write_new(dest/receipt_file,receipt_raw)
        retained+=report["retained_output_bytes"]
        all_generated &= report["state"]=="complete"
        receipts.append({"group":i,"state":report["state"],"receipt_file":receipt_file,
                        "receipt_sha256":_hash(receipt_raw)})
    result={**preview,"state":"generated" if all_generated else "incomplete","groups":receipts,
            "retained_output_bytes":retained,"automatic_retry":False}
    write_new(dest/"series-receipt.json",_canonical(result))
    return result


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("plan","source_root","output_root"):
        p.add_argument(name,type=Path)
    p.add_argument("--sha256",required=True);p.add_argument("--accept")
    try:
        result=series(**vars(p.parse_args()))
        print(json.dumps(result,ensure_ascii=True,indent=2))
        return 1 if result["state"]=="incomplete" else 0
    except (OSError,ValueError,RecursionError) as error:
        p.error(str(error))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
