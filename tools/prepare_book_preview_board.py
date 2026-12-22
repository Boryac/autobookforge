"""Prepare one complete bounded, exact EPUB spine review board without a browser."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from check_epub_stylesheet_links import OCF,OPF,local_path
from compare_epub_baseline import signature
from editorial_proposal import read_bounded,write_new
from prepare_layout_preview_board import gallery,local_member,MAX_BOARD,MAX_EPUB,SHA
from prove_epub_chapter_browser import frame_source
from target_storage_status import ordinary_root
from validation_storage_budget import admit_proof


def build_book_board(root,epub,pin,output):
    root=ordinary_root(root)
    epub,output=local_member(root,epub),local_member(root,output)
    if (epub.suffix.lower()!=".epub" or output.suffix.lower()!=".html" or output.exists()
            or not isinstance(pin,str) or not SHA.fullmatch(pin)):
        raise ValueError("choose one pinned local EPUB and a new local HTML review")
    admit_proof(root,output)
    artifact=read_bounded(epub,MAX_EPUB)
    if sha256(artifact).hexdigest()!=pin:
        raise ValueError("EPUB pin changed")
    count=len(signature(artifact))
    if not 1<=count<=16:
        raise ValueError("complete board restricted to 1–16 declared spine entries")
    with ZipFile(BytesIO(artifact)) as archive:
        def read(name,limit):
            info=archive.getinfo(name)
            if info.file_size>limit:
                raise ValueError("package metadata exceeds review bound")
            return archive.read(info)
        container=ET.fromstring(read("META-INF/container.xml",64*1024))
        package_path=local_path("",container.find(f"{OCF}rootfiles/{OCF}rootfile").get("full-path"))
        package=ET.fromstring(read(package_path,1024*1024))
        manifest={item.get("id"):item.get("href") for item in package.findall(f"{OPF}manifest/{OPF}item")}
        spine=package.findall(f"{OPF}spine/{OPF}itemref")
        labels=[Path(local_path(package_path,manifest[item.get("idref")])).name for item in spine]
    if count!=len(labels):
        raise ValueError("declared spine mismatch")
    rows=[];total=0
    for ordinal,label in enumerate(labels,1):
        on=frame_source(artifact,ordinal,True);off=frame_source(artifact,ordinal,False)
        total+=len(on.encode("utf8"))+len(off.encode("utf8"))
        if total>MAX_BOARD:
            raise ValueError("complete book preview exceeds board source budget")
        rows.append({"label":f"{ordinal:02d} {label}","style":"EPUB","sha256":pin,
                     "spine_ordinal":ordinal,"css_on":on,"css_off":off})
    result=gallery(rows,whole_book=True)
    if len(result)>MAX_BOARD:
        raise ValueError("serialized book board exceeds 8 MiB")
    write_new(output,result)
    return {"kind":"complete-book-static-preview-v1","epub_sha256":pin,"spine_count":count,
            "complete_spine":True,"board_sha256":sha256(result).hexdigest(),"bytes":len(result),
            "visual_verified":False,"publication_approved":False}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("epub",type=Path)
    parser.add_argument("pin")
    parser.add_argument("output",type=Path)
    try:
        print(json.dumps(build_book_board(**vars(parser.parse_args())),ensure_ascii=True))
    except (OSError,ValueError,KeyError,ET.ParseError) as error:
        parser.error(str(error))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
