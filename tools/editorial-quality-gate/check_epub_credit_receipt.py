"""Verify supplied raster and paired credit expectations in an exact local EPUB."""
import argparse
import hashlib
import json
from pathlib import Path
import re
from urllib.parse import urlsplit

import capture_epub_contact_sheet as local

HTML = "{http://www.w3.org/1999/xhtml}"
TYPE = "{http://www.idpf.org/2007/ops}type"
RECORDS = {HTML+"p",HTML+"li"}


def paired_record_count(section, source, license_url):
    def links(node):
        for child in node:
            if child.tag in RECORDS:
                continue
            if child.tag==HTML+"a":
                yield child.get("href")
            yield from links(child)
    return sum({source,license_url}.issubset(set(links(node))) for node in section.iter() if node.tag in RECORDS)


def inspect(book, raster_sha, source, license_url, expected_count):
    if not re.fullmatch(r"[a-fA-F0-9]{64}",raster_sha) or not 1<=expected_count<=256:
        raise ValueError("expected exact raster SHA and occurrence count")
    if source==license_url or any(len(value)>512 or (u:=urlsplit(value)).scheme!="https" or not u.hostname
                                 or u.username or u.password for value in (source,license_url)):
        raise ValueError("provide two distinct exact HTTPS link expectations")
    root=book.xml("META-INF/container.xml").find(f"{local.CONTAINER}rootfiles/{local.CONTAINER}rootfile")
    opf_path=root.get("full-path")
    opf=book.xml(opf_path)
    manifest={}
    for item in opf.findall(f"{local.OPF}manifest/{local.OPF}item"):
        target=local.resolve(opf_path,item.get("href",""))
        key=item.get("id")
        if not key or key in manifest or not target or target[1] or target[0] not in book.files:
            raise ValueError("invalid or duplicate manifest entry")
        manifest[key]=(target[0],item.get("media-type"))
    encoded={}
    placements=0
    records=0
    seen=set()
    for ref in opf.findall(f"{local.OPF}spine/{local.OPF}itemref"):
        member,mime=manifest[ref.get("idref")]
        if mime!="application/xhtml+xml" or member in seen:
            continue
        seen.add(member)
        tree=book.xml(member)
        for sect in tree.iter(HTML+"section"):
            if "credits" in sect.get(TYPE,"").split():
                records+=paired_record_count(sect,source,license_url)
        for img in tree.iter(HTML+"img"):
            target=local.resolve(member,img.get("src",""))
            if not target or target[1] or target[0] not in book.files:
                continue
            name=target[0]
            if not name.lower().endswith((".jpg",".jpeg",".png",".webp",".gif")):
                continue
            if name not in encoded:
                encoded[name]=hashlib.sha256(book.read(name)).hexdigest()
            placements+=encoded[name]==raster_sha.lower()
    return {"passed":placements==expected_count and records==1,"matched_raster_reference_count":placements,
            "expected_reference_count":expected_count,"same_record_exact_link_pair_count":records,
            "scope":"Caller-supplied exact byte and link matching; no intrinsic image-to-credit ID, verification of hosted source, rights determination, or legal certification."}


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("epub",type=Path)
    p.add_argument("epub_sha")
    p.add_argument("--raster-sha",required=True)
    p.add_argument("--source",required=True)
    p.add_argument("--license",required=True)
    p.add_argument("--placements",type=int,required=True)
    a=p.parse_args()
    old=local.REQUIRED
    local.REQUIRED=set()
    try:
        b=local.Book(a.epub,a.epub_sha)
        try:
            result=inspect(b,a.raster_sha,a.source,a.license,a.placements)
        finally:
            b.archive.close()
    finally:
        local.REQUIRED=old
    print(json.dumps(result,indent=2))
    return 0 if result["passed"] else 1


if __name__=="__main__":
    raise SystemExit(main())
