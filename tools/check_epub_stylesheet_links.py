"""Check plain local stylesheet links from EPUB spine XHTML; not CSS or EPUB conformance."""
import argparse
from collections import Counter
import json
import posixpath
from urllib.parse import urlsplit
from xml.etree import ElementTree as ET
from zipfile import BadZipFile, ZipFile


OCF = "{urn:oasis:names:tc:opendocument:xmlns:container}"
OPF = "{http://www.idpf.org/2007/opf}"
HTML = "{http://www.w3.org/1999/xhtml}"


def local_path(base, value):
    href = urlsplit(value)
    if (href.scheme or href.netloc or href.fragment or href.query or not href.path
            or href.path.startswith("/") or any(c in value for c in "%\\?#")):
        return None
    member = posixpath.normpath(posixpath.join(posixpath.dirname(base), href.path))
    return None if member in (".", "..") or member.startswith("../") else member


def inspect_links(source):
    result = {"ok": False, "checked": 0, "skipped": 0, "findings": []}
    findings = result["findings"]
    try:
        with ZipFile(source) as archive:
            members = Counter(archive.namelist())
            remaining = 32 * 1024 * 1024

            def xml(member, limit=4 * 1024 * 1024):
                nonlocal remaining
                if members[member] != 1:
                    raise ValueError("missing or duplicate XML")
                limit = min(limit, remaining)
                info = archive.getinfo(member)
                if info.file_size > limit:
                    raise ValueError("XML budget")
                with archive.open(info) as stream:
                    data = stream.read(limit + 1)
                if len(data) > limit:
                    raise ValueError("XML budget")
                remaining -= len(data)
                return ET.fromstring(data)

            container = xml("META-INF/container.xml", 64 * 1024)
            roots = container.findall(f"{OCF}rootfiles/{OCF}rootfile")
            if len(roots) != 1:
                raise ValueError("requires one package")
            opf_path = local_path("", roots[0].get("full-path", ""))
            if not opf_path:
                raise ValueError("requires local package")
            package = xml(opf_path)
            manifest = package.findall(f"{OPF}manifest/{OPF}item")
            spine = package.findall(f"{OPF}spine/{OPF}itemref")
            ids = Counter(item.get("id") for item in manifest)
            items = {item.get("id"): item for item in manifest}
            sheet_paths = Counter(local_path(opf_path, item.get("href", ""))
                                  for item in manifest if item.get("media-type") == "text/css")
            if not spine:
                raise ValueError("requires spine")
            checked_documents = set()
            for entry in spine:
                ref = entry.get("idref")
                if not ref or ids[ref] != 1:
                    raise ValueError("unresolved spine")
                item = items[ref]
                chapter = local_path(opf_path, item.get("href", ""))
                if item.get("media-type") != "application/xhtml+xml" or not chapter:
                    result["skipped"] += 1
                    continue
                if chapter in checked_documents:
                    continue
                checked_documents.add(chapter)
                doc = xml(chapter)
                if doc.tag != HTML + "html":
                    raise ValueError("invalid XHTML root")
                for link in doc.findall(f"{HTML}head/{HTML}link"):
                    if "stylesheet" not in link.get("rel", "").lower().split():
                        continue
                    href = link.get("href", "")
                    target = local_path(chapter, href)
                    if target is None and href:
                        result["skipped"] += 1
                        continue
                    result["checked"] += 1
                    if target is None or sheet_paths[target] != 1 or members[target] != 1:
                        findings.append("missing-or-ambiguous-local-stylesheet")
    except (BadZipFile, ValueError, ET.ParseError, OSError, RuntimeError, NotImplementedError):
        findings.append("package-outside-probe-scope-or-unreadable")
    result["ok"] = not findings
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("epub", help="local EPUB path")
    args = parser.parse_args()
    result = inspect_links(args.epub)
    print(json.dumps(result))
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
