"""Export an exact reviewed cleaner candidate with explicitly confirmed chapters, no second cleaner."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory
from autobookforge.core.confirmed_chapter_scope import MAX_MANIFEST
from autobookforge.core.reviewed_cleaner_export import (
    STYLES, LANGUAGES, confirmed_book, render_reviewed_cleaner_epub, validate_edition_options,
)
from approve_cleaner_draft import MAX_SOURCE, MAX_REPORT, MAX_DECISION, validate
from editorial_proposal import read_bounded, write_new


def h(data):
    return sha256(data).hexdigest()


def export(args):
    if args.output.suffix.lower()!=".epub" or os.path.lexists(args.output):
        raise ValueError("new EPUB destination required")
    if args.source.suffix.lower()!=".txt" or args.candidate.suffix.lower()!=".txt":
        raise ValueError("explicit original and reviewed TXT copy required")
    validate_edition_options(args.title, args.author, args.language, args.style)
    raw=read_bounded(args.source,MAX_SOURCE); report=read_bounded(args.report,MAX_REPORT)
    decision=read_bounded(args.decision,MAX_DECISION); candidate=read_bounded(args.candidate,MAX_SOURCE*2)
    if validate(raw,args.source.name,report,decision)!=candidate:
        raise ValueError("supplied candidate does not equal the exact accepted cleaner draft")
    scope=read_bounded(args.scope,MAX_MANIFEST)
    with TemporaryDirectory() as tmp:
        staged=Path(tmp)/"edition.epub"
        chapter_count=render_reviewed_cleaner_epub(candidate,scope,staged,title=args.title,author=args.author,
                                                   language=args.language,style=args.style)
        payload=read_bounded(staged,32*1024*1024)
    write_new(args.output,payload)
    return {"state":"accepted_source_export_candidate_written","source_sha256":h(raw),
            "cleaner_report_sha256":h(report),"cleaner_decision_sha256":h(decision),
            "approved_candidate_sha256":h(candidate),"confirmed_scope_sha256":h(scope),
            "epub_sha256":h(payload),"chapter_count":chapter_count,
            "second_cleaning_performed":False,"publication_approved":False}


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ("source","report","decision","candidate","scope","output"):
        p.add_argument(arg,type=Path)
    p.add_argument("--title",required=True);p.add_argument("--author",required=True)
    p.add_argument("--style",choices=STYLES,default="literary")
    p.add_argument("--language",choices=LANGUAGES,default="zh-Hans")
    try:
        result=export(p.parse_args())
        print(json.dumps(result))
    except (OSError,ValueError,KeyError,TypeError,RecursionError) as err:
        p.exit(1,f"Approved-source EPUB refused: {err}\n")


if __name__=="__main__":main()
