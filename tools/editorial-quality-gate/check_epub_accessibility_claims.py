"""Read known literal EPUB accessibility declarations; not an accessibility audit."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import re
import xml.etree.ElementTree as ET
from zipfile import ZipFile

from check_book_roles import CAPS, CONTAINER, OPF, member_name, resolve

HTML = "{http://www.w3.org/1999/xhtml}"
PROPERTIES = ("schema:accessMode", "schema:accessModeSufficient", "schema:accessibilityFeature",
              "schema:accessibilityHazard", "schema:accessibilitySummary", "dcterms:conformsTo")


def inspect_snapshot(data, expected_sha):
    max_entries, max_sum, max_member, max_xml = CAPS
    if len(data)>max_sum or hashlib.sha256(data).hexdigest()!=expected_sha.lower():
        raise ValueError("expected exact bounded archive digest")
    with ZipFile(io.BytesIO(data)) as z:
        entries=z.infolist()
        files=[e for e in entries if not e.is_dir()]
        names={e.filename for e in files}
        if (len(entries)>max_entries or len(files)!=len(names) or sum(e.file_size for e in files)>max_sum
                or any(e.flag_bits&1 or e.file_size>max_member or not member_name(e.filename) for e in files)):
            raise ValueError("unsafe or oversized archive members")
        if z.getinfo("mimetype").file_size!=20 or z.read("mimetype")!=b"application/epub+zip":
            raise ValueError("expected EPUB mimetype")
        def xml(member):
            entry=z.getinfo(member)
            if entry.file_size>max_xml:
                raise ValueError("XML member exceeds bound")
            raw=z.read(entry)
            text=raw.decode("utf-16" if raw.startswith((b"\xff\xfe",b"\xfe\xff")) else "utf-8-sig")
            text=re.sub(r"<!DOCTYPE\s+html\s*>","",text,count=1,flags=re.I)
            if "\x00" in text or re.search(r"<!\s*(?:DOCTYPE|ENTITY)\b",text,re.I):
                raise ValueError("unsupported XML declarations")
            return ET.fromstring(text)
        roots=xml("META-INF/container.xml").findall(f"{CONTAINER}rootfiles/{CONTAINER}rootfile")
        if len(roots)!=1 or roots[0].get("media-type")!="application/oebps-package+xml":
            raise ValueError("expected one OPF document")
        path=roots[0].get("full-path","")
        if not member_name(path):
            raise ValueError("invalid OPF path")
        book=xml(path)
        if book.tag!=f"{OPF}package" or not book.get("version","").startswith("3"):
            raise ValueError("expected EPUB 3")
        props={k:{"count":0,"empty":0,"token_alternativeText":0} for k in PROPERTIES}
        for node in book.findall(f"{OPF}metadata/{OPF}meta"):
            key=node.get("property")
            if key not in props or node.get("refines"):
                continue
            text="".join(node.itertext()).strip()
            m=props[key];m["count"]+=1;m["empty"]+=not text
            if key=="schema:accessibilityFeature" and text=="alternativeText":m["token_alternativeText"]+=1
        manifest={}
        for entry in book.findall(f"{OPF}manifest/{OPF}item"):
            item=entry.get("id")
            target=resolve(path,entry.get("href",""))
            if not item or item in manifest or not target or target[1] or target[0] not in names:
                raise ValueError("invalid manifest item")
            manifest[item]=(target[0],entry.get("media-type"))
        seen=set(); counts={"xhtml_spine_documents":0,"img":0,"no_alt_attribute":0,"empty_alt_attribute":0}
        for entry in book.findall(f"{OPF}spine/{OPF}itemref"):
            member,mime=manifest[entry.get("idref")]
            if mime!="application/xhtml+xml" or member in seen:
                continue
            seen.add(member);counts["xhtml_spine_documents"]+=1
            for image in xml(member).iter(HTML+"img"):
                counts["img"]+=1
                alt=image.get("alt")
                if alt is None:counts["no_alt_attribute"]+=1
                elif not alt.strip():counts["empty_alt_attribute"]+=1
        warning=props["schema:accessibilityFeature"]["token_alternativeText"]>0 and counts["no_alt_attribute"]>0
        return {"sha256":expected_sha.lower(),"literal_property_counts":props,"spine_image_inventory":counts,
                "review_signal":"declared-alternativeText-with-missing-img-alt-attributes" if warning else None,
                "scope":"Literal exact prefixes and unrefined OPF text only; CRC for members inspected. Empty or missing alt does not determine decoration, equivalent names, accessibility or conformance. No certification."}


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("file",type=Path)
    p.add_argument("sha256")
    a=p.parse_args()
    if not a.file.is_file() or a.file.is_symlink() or str(a.file.resolve()).startswith(("//",chr(92)*2)):
        p.error("choose an ordinary local EPUB")
    with a.file.open("rb") as f:
        data=f.read(CAPS[1]+1)
    result=inspect_snapshot(data,a.sha256)
    print(json.dumps(result,indent=2))
    return 1 if result["review_signal"] else 0


if __name__=="__main__":
    raise SystemExit(main())
