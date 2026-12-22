"""Compare bounded EPUBs for declared-spine text and selected semantic structures."""
from __future__ import annotations

import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import stat
from urllib.parse import urlsplit
from xml.etree import ElementTree as ET
from zipfile import BadZipFile, ZipFile

from check_epub_stylesheet_links import HTML, OCF, OPF, local_path
from editorial_proposal import read_bounded


MAX_ARCHIVE = 32 * 1024 * 1024
MAX_XML = 8 * 1024 * 1024
MAX_MEMBER = 1024 * 1024
EPUB_TYPE = "{http://www.idpf.org/2007/ops}type"
XML_BASE = "{http://www.w3.org/XML/1998/namespace}base"


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def signature(raw: bytes) -> list:
    require(len(raw) <= MAX_ARCHIVE, "archive budget")
    with ZipFile(BytesIO(raw)) as archive:
        names = archive.namelist()
        require(len(names) <= 2048 and len(names) == len(set(names)), "archive member count or duplicates")
        require(all(not name.startswith("/") and not any(c in name for c in "\\:%")
                    and ".." not in name.split("/") for name in names), "unsupported archive member path")
        members = set(names)
        remaining = MAX_XML

        def xml(name, limit=MAX_MEMBER):
            nonlocal remaining
            require(name in members, "missing XML member")
            info = archive.getinfo(name)
            limit = min(limit, remaining)
            require(info.file_size <= limit and not stat.S_ISLNK(info.external_attr >> 16), "XML budget or type")
            with archive.open(info) as stream:
                content = stream.read(limit + 1)
            require(len(content) <= limit, "XML budget")
            remaining -= len(content)
            text = content.decode("utf-8-sig")
            text = text.replace("<!DOCTYPE html>", "", 1)
            require(not any(token in text for token in ("\x00", "<!DOCTYPE", "<!ENTITY")), "unsupported XML declaration")
            root = ET.fromstring(text)
            require(not any(XML_BASE in node.attrib for node in root.iter()), "XML base is outside the probe")
            return root

        roots = xml("META-INF/container.xml", 64 * 1024).findall(f"{OCF}rootfiles/{OCF}rootfile")
        require(len(roots) == 1, "requires one declared package")
        opf = local_path("", roots[0].get("full-path", ""))
        require(opf is not None, "unsupported package path")
        package = xml(opf)
        require(package.tag == f"{OPF}package", "invalid package root")
        items = {}
        for item in package.findall(f"{OPF}manifest/{OPF}item"):
            key = item.get("id")
            require(key and key not in items, "missing or duplicate manifest ID")
            items[key] = item
        spine = package.findall(f"{OPF}spine/{OPF}itemref")
        require(1 <= len(spine) <= 256, "spine budget")
        documents = {}
        for entry in spine:
            item = items.get(entry.get("idref"))
            require(item is not None and item.get("media-type") == "application/xhtml+xml", "unsupported spine entry")
            path = local_path(opf, item.get("href", ""))
            require(path is not None and path not in documents, "duplicate or unsupported spine path")
            root = xml(path)
            bodies = root.findall(f"{HTML}body")
            require(root.tag == f"{HTML}html" and len(bodies) == 1, "expected one XHTML body")
            for node in root.iter():
                require(node.tag != f"{HTML}script" and not any(key.lower().startswith("on") for key in node.attrib)
                        and not (node.tag == f"{HTML}meta" and node.get("http-equiv", "").lower() == "refresh"),
                        "active XHTML behavior outside the probe")
            body = bodies[0]
            anchors = set()
            for node in body.iter():
                anchor = node.get("id")
                if anchor is not None:
                    require(anchor and anchor not in anchors, "empty or duplicate XHTML ID")
                    anchors.add(anchor)
            documents[path] = (len(documents), body, anchors, entry.get("linear", "yes"))

        def target(path, href):
            parsed = urlsplit(href)
            if parsed.scheme in {"http", "https", "mailto"}:
                return ("external", href)
            require(not parsed.scheme and not parsed.netloc and not parsed.query
                    and not any(c in href for c in "%\\?"), "unsupported link target")
            dest = local_path(path, parsed.path) if parsed.path else path
            require(dest in documents, "link resolves outside the XHTML spine")
            ordinal, _, anchors, _ = documents[dest]
            require(not parsed.fragment or parsed.fragment in anchors, "missing fragment target")
            return ("spine", ordinal, parsed.fragment)

        result = []
        for path, (_, body, _, linear) in documents.items():
            offset = 0
            text_hash = sha256()
            events = []

            def add_text(value):
                nonlocal offset
                if value:
                    offset += len(value)
                    text_hash.update(value.encode("utf-8"))

            def walk(node, depth):
                start = offset
                tag = node.tag
                require(depth <= 96 and tag.startswith(HTML), "unsupported XHTML depth or embedded namespace")
                kind = tag[len(HTML):]
                require(kind not in {"script", "template", "iframe", "object", "embed", "audio", "video"},
                        "embedded behavior or media outside the probe")
                if kind == "style":
                    return
                if node.get("id") is not None or "hidden" in node.attrib or node.get("aria-hidden") is not None:
                    events.append(("anchor-or-visibility", start, node.get("id"), "hidden" in node.attrib,
                                   node.get("aria-hidden")))
                add_text(node.text)
                for child in node:
                    walk(child, depth + 1)
                    add_text(child.tail)
                if kind == "a" and "href" in node.attrib:
                    events.append(("a", start, offset, node.get(EPUB_TYPE), target(path, node.get("href"))))
                elif kind in {"h1", "h2", "h3", "h4", "h5", "h6", "br", "img", "ruby"} or node.get(EPUB_TYPE):
                    events.append((kind, start, offset, node.get(EPUB_TYPE), node.get("alt") if kind == "img" else None))

            walk(body, 0)
            fingerprint = sha256(json.dumps(events, ensure_ascii=False, separators=(",", ":")).encode()).hexdigest()
            result.append((linear, text_hash.hexdigest(), fingerprint))
        return result


def compare(baseline: bytes, candidate: bytes) -> dict:
    result = {"state": "unverifiable", "baseline_sha256": sha256(baseline).hexdigest(),
              "candidate_sha256": sha256(candidate).hexdigest(), "findings": []}
    signatures = []
    for side, artifact in (("baseline", baseline), ("candidate", candidate)):
        try:
            signatures.append(signature(artifact))
        except (BadZipFile, ValueError, ET.ParseError, OSError, RuntimeError, NotImplementedError) as error:
            result["findings"].append({"side": side, "reason": str(error) if type(error) is ValueError else "invalid or unsupported EPUB"})
    if len(signatures) != 2:
        return result
    before, after = signatures
    if len(before) != len(after):
        result["findings"].append({"reason": "spine document count changed"})
    for ordinal, (old, new) in enumerate(zip(before, after), 1):
        for index, reason in enumerate(("spine linearity changed", "exact body text changed",
                                        "checked semantics or links changed")):
            if old[index] != new[index]:
                result["findings"].append({"spine_ordinal": ordinal, "reason": reason})
    result["state"] = "changed" if result["findings"] else "matched_scope"
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    try:
        result = compare(read_bounded(args.baseline, MAX_ARCHIVE), read_bounded(args.candidate, MAX_ARCHIVE))
    except (OSError, ValueError):
        result = {"state": "unverifiable", "findings": [{"reason": "local EPUB unreadable or outside input budget"}]}
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return {"matched_scope": 0, "changed": 1, "unverifiable": 2}[result["state"]]


if __name__ == "__main__":
    raise SystemExit(main())
