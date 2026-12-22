"""Package explicitly declared public paragraphs from a verified EPUB for offline review."""
from __future__ import annotations

import argparse
from hashlib import sha256
from html import escape
import json
from pathlib import Path
from zipfile import BadZipFile, ZIP_STORED, ZipFile

from archive_epub_delivery import _local, _write_new, verify_epub
from editorial_proposal import read_bounded
from autobookforge.api.artifact_review import _DECISIONS, _ISSUES
from autobookforge.api.artifact_spine import _open_epub_package, visit_epub_documents

_SCOPE = "autobookforge.epub-public-excerpt-selection.v1"
_SCHEMA = "autobookforge.epub-public-excerpt-review.v1"
_HTML = "{http://www.w3.org/1999/xhtml}"
_OPF = "{http://www.idpf.org/2007/opf}"
_SELECTION_BYTES = 64 * 1024
_FORBIDDEN_CHARS = frozenset("\u202a\u202b\u202c\u202d\u202e\u2066\u2067\u2068\u2069")


def _require(condition, message):
    if not condition:
        raise ValueError(message)


def _literal(value, maximum):
    return (isinstance(value,str) and 0 < len(value) <= maximum and value.strip() == value
            and not any(ord(ch) < 32 or 127 <= ord(ch) <= 159 or ch in _FORBIDDEN_CHARS for ch in value))


def _unique(pairs):
    result = {}
    for key, value in pairs:
        _require(key not in result, "Duplicate selection key.")
        result[key] = value
    return result


def read_selection(path: Path):
    raw = read_bounded(_local(path),_SELECTION_BYTES)
    selection = json.loads(raw.decode("utf-8"),object_pairs_hook=_unique)
    _require(isinstance(selection,dict) and selection.keys()=={"schema","chapters"}
             and selection["schema"]==_SCOPE and isinstance(selection["chapters"],list)
             and 1 <= len(selection["chapters"]) <= 3, "Unsupported excerpt selection.")
    last = 0
    for row in selection["chapters"]:
        _require(isinstance(row,dict) and row.keys()=={"ordinal","title","paragraphs"}
                 and type(row["ordinal"]) is int and last < row["ordinal"] <= 256
                 and _literal(row["title"],160) and isinstance(row["paragraphs"],list)
                 and 1 <= len(row["paragraphs"]) <= 8 and all(_literal(p,4096) for p in row["paragraphs"])
                 and len(set(row["paragraphs"]))==len(row["paragraphs"]),
                 "Choose unique, ordered chapters and exact public paragraphs.")
        last=row["ordinal"]
    return selection["chapters"]


def _visible_attributes(node):
    return ("hidden" not in node.attrib and "style" not in node.attrib
            and node.get("aria-hidden","").lower() != "true")


def _select(payload, digest, rows):
    requested = {row["ordinal"]:row for row in rows}
    found = {}
    ordinal = 0

    def visit(name, document):
        nonlocal ordinal
        if name is None:
            return
        ordinal += 1
        row=requested.get(ordinal)
        if row is None:
            return
        title=document.findtext(_HTML+"head/"+_HTML+"title","").strip()
        body=document.find(_HTML+"body")
        classes = {"abf-indent-space","abf-indent-css","abf-indent-spacing"}
        extra = {"abf-vertical","abf-chapter-opener"}
        groups=[]
        for wrapper in body:
            tokens=set(wrapper.get("class","").split())
            if (wrapper.tag==_HTML+"div" and len(tokens & classes)==1 and tokens <= classes | extra
                and _visible_attributes(wrapper)):
                groups.extend(node for node in wrapper if node.tag==_HTML+"div" and node.get("class")=="chapter-body")
        _require(title==row["title"] and len(groups)==1 and _visible_attributes(document) and _visible_attributes(body)
                 and _visible_attributes(groups[0]), "Selection does not identify one ordinary public chapter body.")
        group=groups[0]
        direct=list(group)
        all_paragraphs=[("".join(node.itertext()),node) for node in group.iter(_HTML+"p")]
        positions=[]
        for exact in row["paragraphs"]:
            matches=[node for text,node in all_paragraphs if text==exact]
            _require(len(matches)==1 and matches[0] in direct and not matches[0].attrib and not len(matches[0]),
                     "Paragraph is missing, ambiguous, hidden, or not a plain direct body paragraph.")
            positions.append(direct.index(matches[0]))
        _require(positions==sorted(positions),"Selected paragraphs must follow actual chapter order.")
        found[ordinal]=name

    visit_epub_documents(payload,digest,visit)
    _require(set(found)==set(requested),"Selected spine item not found.")
    evidence=[]
    with _open_epub_package(payload,digest) as (archive, members, _, package):
        spine=package.findall(_OPF+"spine/"+_OPF+"itemref")
        by_id={item.get("id"):item for item in package.findall(_OPF+"manifest/"+_OPF+"item")}
        for row in rows:
            number=row["ordinal"]
            ref=spine[number-1]
            item=by_id[ref.get("idref")]
            _require(ref.get("linear","yes")=="yes" and "nav" not in item.get("properties","").split(),
                     "Navigation/nonlinear items are not ordinary review chapters.")
            member=archive.read(members[found[number]])
            evidence.append({"ordinal":number,"title":row["title"],"chapter_member_sha256":sha256(member).hexdigest(),
                             "paragraph_sha256":[sha256(text.encode("utf-8")).hexdigest() for text in row["paragraphs"]]})
    return evidence


def _html(rows):
    decision_labels={"no_issue_observed":"未发现问题","revise":"建议修改","unable_to_review":"无法审阅"}
    issue_labels={"layout":"排版","content":"内容","accessibility":"无障碍","links":"链接",
                  "rights":"权利材料","other":"其他"}
    out=['<!doctype html><html lang="zh"><head><meta charset="utf-8">',
         '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; base-uri \'none\'; form-action \'none\'">',
         '<title>公开选段审阅</title></head><body><main><h1>公开选段审阅</h1>',
         '<p>仅审阅以下经作者勾选的公开文字；无整书或出版批准。</p>']
    for row in rows:
        out += ['<section><h2>'+escape(row["title"])+'</h2>']
        out += ['<p>'+escape(text)+'</p>' for text in row["paragraphs"]]
        out += ['</section>']
    out += ['<section><h2>审阅提示</h2><p>结论：'
            +'、'.join(decision_labels[code] for code in sorted(_DECISIONS))+'。</p><p>问题分类：'
            +'、'.join(issue_labels[code] for code in sorted(_ISSUES))+'。</p></section></main></body></html>']
    return "".join(out).encode("utf-8")


def _prepare(epub, selection, digest):
    payload=verify_epub(epub,digest)
    rows=read_selection(selection)
    entries=_select(payload,digest,rows)
    review_html=_html(rows)
    evidence={"schema":_SCHEMA,"scope":"explicit_public_paragraphs","source_sha256":digest,
              "source_bytes":len(payload),"selected":entries,"review_html_sha256":sha256(review_html).hexdigest(),
              "review_html_bytes":len(review_html),"whole_book_review":False}
    token=sha256(json.dumps(evidence,ensure_ascii=False,sort_keys=True,separators=(",",":")).encode("utf-8")).hexdigest()
    return dict(evidence,accept=token),review_html


def preview(epub: Path, selection: Path, digest: str) -> dict:
    evidence,_=_prepare(epub,selection,digest)
    return dict(evidence,state="preview")


def package_review(epub: Path, selection: Path, digest: str, accept: str, output: Path) -> dict:
    evidence,markup=_prepare(epub,selection,digest)
    _require(evidence["accept"]==accept,"Accept value does not match exact public selection.")
    manifest=json.dumps(evidence,ensure_ascii=False,sort_keys=True,indent=2).encode("utf-8")
    def write(path):
        with ZipFile(path,"x",compression=ZIP_STORED) as archive:
            archive.writestr("review.html",markup)
            archive.writestr("manifest.json",manifest)
        with ZipFile(path) as archive:
            _require(archive.namelist()==["review.html","manifest.json"]
                     and archive.read("review.html")==markup and archive.read("manifest.json")==manifest,
                     "Packaged review bytes changed.")
    _write_new(output,".zip",write)
    return dict(evidence,state="packaged")


def main():
    cli=argparse.ArgumentParser(description=__doc__)
    sub=cli.add_subparsers(dest="action",required=True)
    for name in ("preview","pack"):
        p=sub.add_parser(name)
        p.add_argument("epub",type=Path)
        p.add_argument("selection",type=Path)
        p.add_argument("--sha256",required=True)
        if name=="pack":
            p.add_argument("output",type=Path)
            p.add_argument("--accept",required=True)
    args=cli.parse_args()
    try:
        result=(preview(args.epub,args.selection,args.sha256) if args.action=="preview"
                else package_review(args.epub,args.selection,args.sha256,args.accept,args.output))
    except (OSError,ValueError,BadZipFile,RuntimeError,NotImplementedError):
        print(json.dumps({"state":"rejected","message":"Exact source, public selection, acceptance or fresh output check failed."}))
        return 1
    print(json.dumps(result,ensure_ascii=False,indent=2))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
