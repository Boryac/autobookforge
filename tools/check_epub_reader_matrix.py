"""Verify explicitly recorded reader observations against exact local EPUB and evidence."""
from __future__ import annotations

import argparse
from datetime import date
from hashlib import sha256
import json
from pathlib import Path
import re
from zipfile import BadZipFile

from archive_epub_delivery import _local, verify_epub
from editorial_proposal import read_bounded
from prepare_epub_review_excerpt import _literal, _unique
from autobookforge.api.artifact_receipt import EPUB_RECEIPT_LIMIT, _regular_leaf, read_epub_receipt

_DECLARATION = "autobookforge.epub-reader-observations.v1"
_SCHEMA = "autobookforge.epub-reader-matrix.v1"
_CHECKS = ("toc_navigation","annotation_return","large_text","reading_order")
_MAX_EVIDENCE = 4 * 1024 * 1024
_MAX_TOTAL_EVIDENCE = 16 * 1024 * 1024
_HEX = re.compile(r"[0-9a-f]{64}")
_SAFE_BASENAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9_.-]{0,95}")


def _require(ok,message):
    if not ok:
        raise ValueError(message)


def _sha(value):
    return isinstance(value,str) and bool(_HEX.fullmatch(value))


def _setup(row):
    keys={"device","application","version","recorded_on","orientation","theme","large_text_percent","checks"}
    _require(isinstance(row,dict) and row.keys()==keys and all(_literal(row[k],80) and not any(
        ch in row[k] for ch in ":/\\"
    ) for k in ("device","application","version")),"Use explicit device/application/version labels.")
    raw_date=row["recorded_on"]
    _require(isinstance(raw_date,str) and len(raw_date)==10 and date.fromisoformat(raw_date).isoformat()==raw_date,
             "Use a recorded observation date.")
    scale=row["large_text_percent"]
    _require(row["orientation"] in ("portrait","landscape") and row["theme"] in ("light","dark","system")
             and type(scale) is int and 100<=scale<=400,"Use explicit orientation, theme and text scale.")
    checks=row["checks"]
    _require(isinstance(checks,dict) and set(checks)<=set(_CHECKS),"Unexpected observation codes.")
    for entry in checks.values():
        _require(isinstance(entry,dict) and entry.get("status") in ("pass","fail","not_checked")
                 and _literal(entry.get("conditions"),160),"Use an explicit recording status and condition.")
        if entry["status"]=="not_checked":
            _require(entry.keys()=={"status","conditions"},"Untested observations must not carry an evidence claim.")
            continue
        _require(entry.keys()=={"status","conditions","evidence"},"Tested observation requires pinned evidence.")
        evidence=entry["evidence"]
        _require(isinstance(evidence,dict) and evidence.keys()=={"file","sha256"}
                 and isinstance(evidence["file"],str) and _SAFE_BASENAME.fullmatch(evidence["file"])
                 and not evidence["file"].endswith(".") and _sha(evidence["sha256"]),"Invalid local evidence declaration.")
        stem=evidence["file"].split(".",1)[0].upper()
        _require(stem not in {"CON","PRN","AUX","NUL",*(f"{prefix}{n}" for prefix in ("COM","LPT") for n in range(1,10))},
                 "Evidence must be an ordinary file basename.")
    return tuple(row[k].casefold() for k in ("device","application","version","orientation","theme"))+(scale,)


def _load(path):
    raw=read_bounded(_local(path),64*1024)
    data=json.loads(raw.decode("utf-8"),object_pairs_hook=_unique)
    _require(isinstance(data,dict) and data.keys()=={"schema","epub_sha256","epub_bytes","readers"}
             and data["schema"]==_DECLARATION and _sha(data["epub_sha256"]) and type(data["epub_bytes"]) is int
             and 0<data["epub_bytes"]<=EPUB_RECEIPT_LIMIT and isinstance(data["readers"],list)
             and 1<=len(data["readers"])<=6,"Invalid matrix declaration.")
    seen=set()
    for row in data["readers"]:
        identity=_setup(row)
        _require(identity not in seen,"Duplicate device/application/setup row.")
        seen.add(identity)
    return data


def verify_matrix(epub: Path, manifest: Path) -> dict:
    declaration=_load(manifest)
    digest=declaration["epub_sha256"]
    size=declaration["epub_bytes"]
    report={"schema":_SCHEMA,"state":"hold","epub_sha256":digest,"epub_bytes":size,
            "independent_device_test":False,"compatibility_certified":False,"readers":[]}
    try:
        current=read_epub_receipt(_local(epub),"offline")
        if current["sha256"]!=digest or current["bytes"]!=size:
            return dict(report,artifact_state="stale")
        verify_epub(epub,digest)
    except (OSError,ValueError,RuntimeError,BadZipFile,NotImplementedError):
        return dict(report,artifact_state="unverified")
    report["artifact_state"]="exact"
    evidence_cache={}
    total=0

    def evidence_value(name):
        nonlocal total
        if name in evidence_cache:
            return evidence_cache[name]
        if len(evidence_cache)>=24 or total>=_MAX_TOTAL_EVIDENCE:
            return None
        try:
            path=manifest.parent/name
            size=_regular_leaf(path).st_size
            if not 0<size<=_MAX_EVIDENCE or total+size+1>_MAX_TOTAL_EVIDENCE:
                raise ValueError("Evidence outside read budget.")
            total+=size+1
            data=read_bounded(path,size)
            if len(data)!=size:
                raise ValueError("Evidence size changed during checking.")
        except (OSError,ValueError):
            evidence_cache[name]=None
        else:
            evidence_cache[name]=sha256(data).hexdigest()
        return evidence_cache[name]

    for position,row in enumerate(declaration["readers"],1):
        setup={key:row[key] for key in ("device","application","version","recorded_on","orientation","theme","large_text_percent")}
        results=[]
        for key in _CHECKS:
            observed=row["checks"].get(key)
            result={"id":key,"state":"not_checked","evidence":"not_claimed"}
            if observed is not None:
                result["reported_state"]=observed["status"]
                if observed["status"]!="not_checked" and not (key=="large_text" and row["large_text_percent"]<150):
                    item=observed["evidence"]
                    actual=evidence_value(item["file"])
                    if actual is None:
                        result.update(state="unverified",evidence="missing_or_unreadable")
                    elif actual!=item["sha256"]:
                        result.update(state="stale",evidence="digest_mismatch")
                    else:
                        result.update(state=observed["status"],evidence="exact",evidence_sha256=actual)
                elif key=="large_text" and observed["status"]!="not_checked":
                    result["condition_supported"]=False
            results.append(result)
        report["readers"].append({"input_ordinal":position,**setup,"results":results})
    if all(item["state"]=="pass" for row in report["readers"] for item in row["results"]):
        report["state"]="all_recorded_pass"
    return report


def main() -> int:
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("epub",type=Path)
    parser.add_argument("manifest",type=Path)
    args=parser.parse_args()
    try:
        report=verify_matrix(args.epub,args.manifest)
    except (OSError,ValueError,RecursionError):
        report={"schema":_SCHEMA,"state":"hold","artifact_state":"unverified",
                "reason":"invalid_declaration","independent_device_test":False,"compatibility_certified":False}
    print(json.dumps(report,ensure_ascii=False,indent=2))
    return 0 if report["state"]=="all_recorded_pass" else 2


if __name__=="__main__":
    raise SystemExit(main())
