"""Create a fresh, public-only standalone EPUB sample from approved exact excerpts."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
from xml.etree import ElementTree as ET
from zipfile import BadZipFile

from archive_epub_delivery import _local, _write_new, verify_epub
from editorial_proposal import read_bounded
from prepare_epub_review_excerpt import _select, _unique, read_selection
from autobookforge.api.artifact_public_sample import (
    build_public_sample, plan_public_sample, validate_public_sample_info, verify_public_sample,
)


def _prepare(source,selection,public,digest):
    payload=verify_epub(source,digest)
    rows=read_selection(selection)
    public_info=json.loads(read_bounded(_local(public),8192).decode("utf-8"),object_pairs_hook=_unique)
    info=validate_public_sample_info(public_info)
    selected=_select(payload,digest,rows)
    return plan_public_sample(digest,len(payload),rows,info,selected),rows


def preview(source: Path,selection: Path,public: Path,digest: str) -> dict:
    plan,_=_prepare(source,selection,public,digest)
    return dict(plan,state="preview")


def create_sample(source: Path,selection: Path,public: Path,digest: str,accept: str,output: Path) -> dict:
    plan,rows=_prepare(source,selection,public,digest)
    if accept!=plan["accept"]:
        raise ValueError("Public scope differs from explicit approval.")
    proof={}
    def write(stage):
        build_public_sample(stage,plan,rows)
        proof.update(verify_public_sample(read_bounded(stage,1024*1024),plan,rows))
    _write_new(output,".epub",write)
    return dict(plan,state="generated_public_sample",**proof)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    sub=parser.add_subparsers(dest="action",required=True)
    for action in ("preview","create"):
        cli=sub.add_parser(action)
        cli.add_argument("source",type=Path)
        cli.add_argument("selection",type=Path)
        cli.add_argument("public",type=Path)
        cli.add_argument("--sha256",required=True)
        if action=="create":
            cli.add_argument("output",type=Path)
            cli.add_argument("--accept",required=True)
    args=parser.parse_args()
    try:
        result=(preview(args.source,args.selection,args.public,args.sha256) if args.action=="preview"
                else create_sample(args.source,args.selection,args.public,args.sha256,args.accept,args.output))
    except (OSError,ValueError,RuntimeError,BadZipFile,ET.ParseError,NotImplementedError):
        print(json.dumps({"state":"rejected","message":"Source, explicit public scope, exact acceptance or fresh sample check failed."}))
        return 1
    print(json.dumps(result,ensure_ascii=False,indent=2))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
