"""Preview and run a small exact-input local EPUB batch sequentially."""
from __future__ import annotations

import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory

from archive_epub_delivery import _digest, _local, _write_new
from check_publisher_asset import unique_fields
from editorial_proposal import read_bounded
from plan_batch_retry import ID, ordinary_directory, source_name_valid
from prepare_epub_review_excerpt import _literal
from repair_epub_primary_language import _TAGS
from autobookforge.api.artifact_spine import inspect_epub_spine, read_epub_package_metadata
from autobookforge.core.epub_builder import STYLE_ALIASES
from autobookforge.pipeline.config import PipelineConfig, StepConfig
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

_PLAN = "autobookforge.local-epub-batch-plan.v1"
_RECEIPT = "autobookforge.local-epub-batch-run.v1"
_JOB_FIELDS = {"id","source","source_sha256","title","author","language","style"}
_SOURCE = 256 * 1024
_TOTAL_SOURCE = 768 * 1024
_EPUB = 2 * 1024 * 1024
_TOTAL_EPUB = 6 * 1024 * 1024
_DC = "{http://purl.org/dc/elements/1.1/}"
_STYLE = tuple(key for key,val in STYLE_ALIASES.items() if key+".css"==val)
_DEVICE = re.compile(r"(?:CON|PRN|AUX|NUL|(?:COM|LPT)[1-9¹²³])(?:\..*)?",re.IGNORECASE)


def _hash(payload):
    return sha256(payload).hexdigest()


def _canonical(obj):
    return json.dumps(obj, ensure_ascii=False,sort_keys=True,separators=(",",":")).encode("utf-8")


def _job(row,ids,sources):
    if not isinstance(row,dict) or row.keys()!=_JOB_FIELDS:
        raise ValueError("Each job needs all seven declared fields.")
    key, name, digest = row["id"],row["source"],row["source_sha256"]
    if (not isinstance(key,str) or not ID.fullmatch(key) or key in ids or not source_name_valid(name)
            or _DEVICE.fullmatch(name[:-4]) or name.casefold() in sources or not isinstance(digest,str)):
        raise ValueError("Job IDs and adjacent TXT names must be distinct and safe.")
    _digest(digest)
    title,author,language,style=(row[key] for key in ("title","author","language","style"))
    if (not _literal(title,120) or not _literal(author,120) or not isinstance(language,str)
            or language not in _TAGS or not isinstance(style,str) or style not in _STYLE):
        raise ValueError("Choose explicit title, author, supported language and canonical style.")
    # The production pipeline uses its sanitized title as a staged basename.
    stem=re.sub(r'[\\/:*?"<>|]',"_",title)[:60]
    if stem.endswith((".", " ")) or _DEVICE.fullmatch(stem):
        raise ValueError("The title would create an unsupported local staged file name.")
    ids.add(key)
    sources.add(name.casefold())


def _source_snapshot(row,source_root):
    data=read_bounded(source_root/row["source"],_SOURCE)
    if not data or _hash(data)!=row["source_sha256"]:
        raise ValueError("At least one source receipt or size does not match.")
    text=data.decode("utf-8-sig")
    if (not text.strip() or text.count("\n")>12000 or
            any((ord(c)<32 and c not in "\t\r\n") or c in "\ufffe\uffff" for c in text)):
        raise ValueError("Input must be bounded ordinary nonblank UTF-8 TXT.")
    return data


def _prepare(plan_file, source_root, output_root, sha):
    ordinary_directory(source_root)
    ordinary_directory(output_root)
    raw=read_bounded(_local(plan_file),16*1024)
    if _hash(raw)!=_digest(sha):
        raise ValueError("Plan bytes do not match the declared SHA-256.")
    plan=json.loads(raw.decode("utf-8"),object_pairs_hook=unique_fields)
    if (not isinstance(plan,dict) or plan.keys()!={"schema","batch_id","jobs"} or plan["schema"]!=_PLAN
            or not isinstance(plan["batch_id"],str) or not ID.fullmatch(plan["batch_id"])
            or not isinstance(plan["jobs"],list) or not 2<=len(plan["jobs"])<=4):
        raise ValueError("Use an explicit batch ID and 2–4 exact TXT jobs.")
    dest=output_root/("batch-"+plan["batch_id"])
    try:
        dest.lstat()
    except FileNotFoundError:
        pass
    else:
        raise FileExistsError("The planned batch destination already exists.")
    ids,sources=set(),set()
    staged=[]
    total=0
    for row in plan["jobs"]:
        _job(row,ids,sources)
        data=_source_snapshot(row,source_root)
        total+=len(data)
        if total>_TOTAL_SOURCE:
            raise ValueError("The total source limit does not match.")
        staged.append((row,data))
    body={"schema":_RECEIPT,"plan_sha256":sha,"batch_id":plan["batch_id"],
          "destination":str(dest),"source_root":str(source_root),"job_count":len(staged),
          "jobs":[{**row,"source_bytes":len(data),"output":"book-"+row["id"]+".epub"} for row,data in staged],
          "mode":"offline_sequential_epub_no_cover_no_fonts_no_llm","source_bytes":total,
          "publication_approved":False}
    return {**body,"accept":_hash(_canonical(body))},dest,staged


class _BatchPipeline(AutoBookPipeline):
    def _font_plan(self, opts, book, title, author):
        # Avoid even registry/planning temp work in the explicitly no-font mode.
        return None


def _export(row,data,staging,allowance):
    source=staging/"source.txt"
    source.write_bytes(data)
    out=staging/"exports"
    pipeline=_BatchPipeline(PipelineConfig(steps=[
        StepConfig("text_clean",options={"remove_ads":False,"normalize_spaces":False,"smart_linebreak":False}),
    ]),cache_dir=str(staging/"cache"))
    result=pipeline.run(str(source),PipelineOptions(output_dir=str(out),formats=["epub"],style=row["style"],
        correct_level=0,cover=False,title=row["title"],author=row["author"],language=row["language"],
        use_cache=False,llm=False,font_embed="none"))
    if (not result.success or not result.epub_check.get("ok") or set(result.output_files)!={"epub"}
            or result.epub_check.get("has_cover") or result.epub_check.get("has_fonts")):
        raise ValueError("Pipeline did not return a locally validated EPUB.")
    artifact=Path(result.output_files["epub"])
    if artifact.parent!=out or artifact.suffix!=".epub":
        raise ValueError("Unexpected private staging artifact location.")
    epub=read_bounded(artifact,allowance)
    digest=_hash(epub)
    index=inspect_epub_spine(epub,digest)
    meta=read_epub_package_metadata(epub,digest)
    if not all([n.text for n in meta.findall(_DC+field)]==[row[key]]
               for field,key in (("title","title"),("creator","author"),("language","language"))):
        raise ValueError("Exported metadata does not match the author plan.")
    return epub,digest,len(index["spine"])


def batch(plan,source_root,output_root,sha,*,accept=None):
    preview,dest,staged=_prepare(plan,source_root,output_root,sha)
    if accept is None:
        return {**preview,"state":"preview","jobs_started":0}
    if accept!=preview["accept"]:
        raise ValueError("Plan, source or destination changed; request a new preview.")
    return _run(preview,dest,staged)


def _run(preview,dest,staged):
    # Exclusive single batch directory. All inputs are already immutable
    # in-memory snapshots; pipeline never reads the original paths.
    dest.mkdir()
    retained=0
    results=[]
    for row,data in staged:
        name="book-"+row["id"]+".epub"
        remaining=min(_EPUB,_TOTAL_EPUB-retained)
        if remaining<=0:
            results.append({"id":row["id"],"status":"not_started_output_budget"})
            continue
        try:
            with TemporaryDirectory(prefix=".batch-job-",dir=dest) as temp:
                epub,digest,spine=_export(row,data,Path(temp),remaining)
            _write_new(dest/name,".epub",lambda stage:stage.write_bytes(epub))
        except Exception:
            results.append({"id":row["id"],"status":"hold_job_failed"})
            continue
        retained+=len(epub)
        results.append({"id":row["id"],"status":"generated","output":name,
                        "output_sha256":digest,"output_bytes":len(epub),"spine_items":spine})
    return {**preview,"state":"complete" if all(item["status"]=="generated" for item in results) else "incomplete",
            "retained_output_bytes":retained,"results":results,"automatic_retry":False}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plan",type=Path)
    parser.add_argument("source_root",type=Path)
    parser.add_argument("output_root",type=Path)
    parser.add_argument("--sha256",required=True)
    parser.add_argument("--accept")
    args=parser.parse_args()
    try:
        report=batch(args.plan,args.source_root,args.output_root,args.sha256,accept=args.accept)
    except (OSError,ValueError,RecursionError):
        print('{"state":"not_started","publication_approved":false}')
        return 2
    print(json.dumps(report,ensure_ascii=True))
    return 1 if report["state"]=="incomplete" else 0


if __name__=="__main__":
    raise SystemExit(main())
