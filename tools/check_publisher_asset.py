"""Offline exact-byte and authored-markup preflight; not approval or rights review."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import posixpath
import re
import stat
from xml.etree import ElementTree as ET
from zipfile import ZipFile, BadZipFile

from chapter_art_markup import stacked_chapter_art


XHTML = "{http://www.w3.org/1999/xhtml}"
BASE_FIELDS = {"chapter", "asset", "derivative_sha256", "evidence_sha256", "alt", "credit"}
FIELDS = BASE_FIELDS | {"after_paragraph"}
OPENER_FIELDS = BASE_FIELDS | {"placement", "chapter_title"}


def local_path(path):
    return (path and not any(c in path for c in "\\:?#%") and
            all(part and part not in (".", "..") for part in path.split("/")))


def bounded_read(stream, limit):
    # Only use descriptor sizes for plain files; ZIP and other virtual streams
    # may not have a descriptor, or may expose one for their backing container.
    disk = type(stream) is io.FileIO or (
        type(stream) is io.BufferedReader and type(stream.raw) is io.FileIO
    )
    requested = min(8192, limit + 1)
    if disk:
        info = os.fstat(stream.fileno())
        if stat.S_ISREG(info.st_mode):
            remaining = max(0, info.st_size - stream.tell())
            if remaining > limit:
                raise ValueError("input-too-large")
            requested = remaining + 1
    data = stream.read(requested)
    if len(data) > limit:
        raise ValueError("input-too-large")
    if not data or (disk and type(stream) is io.BufferedReader and len(data) < requested):
        return data

    # Virtual streams can return short non-EOF reads; files can grow after
    # fstat. Keep the overflow sentinel while limiting each fallback read.
    content = bytearray(data)
    while True:
        chunk = stream.read(min(64 * 1024, limit + 1 - len(content)))
        if not chunk:
            return bytes(content)
        if len(content) + len(chunk) > limit:
            raise ValueError("input-too-large")
        content.extend(chunk)


def check(epub, evidence, manifest):
    findings = []
    result = {"ok": False, "findings": findings, "scope": "bytes-and-authored-markup", "publication_approved": False}
    opener = isinstance(manifest, dict) and set(manifest) == OPENER_FIELDS and manifest["placement"] == "chapter_opener"
    if (not isinstance(manifest, dict) or not (set(manifest) == FIELDS or opener) or
            any(not isinstance(v, str) or not v.strip() or len(v) > 512 for v in manifest.values()) or
            not all(local_path(manifest[k]) for k in ("chapter", "asset")) or
            not manifest["chapter"].endswith(".xhtml") or manifest["asset"] == manifest["chapter"] or
            not all(re.fullmatch("[0-9a-f]{64}", manifest[k]) for k in ("derivative_sha256", "evidence_sha256"))):
        findings.append("invalid-declaration")
        return result
    if not evidence or hashlib.sha256(evidence).hexdigest() != manifest["evidence_sha256"]:
        findings.append("evidence-mismatch")
    try:
        with ZipFile(epub) as archive:
            members = archive.namelist()
            chapter, asset = manifest["chapter"], manifest["asset"]
            if members.count(chapter) != 1 or members.count(asset) != 1:
                findings.append("missing-or-duplicate-archive-member")
                return result
            if archive.getinfo(chapter).file_size > 4 * 1024 * 1024 or archive.getinfo(asset).file_size > 8 * 1024 * 1024:
                findings.append("member-too-large")
                return result
            with archive.open(asset) as stream:
                data = bounded_read(stream, 8 * 1024 * 1024)
            if not data or hashlib.sha256(data).hexdigest() != manifest["derivative_sha256"]:
                findings.append("derivative-mismatch")
            with archive.open(chapter) as stream:
                doc = ET.fromstring(bounded_read(stream, 4 * 1024 * 1024))
        src = posixpath.relpath(asset, posixpath.dirname(chapter) or ".")
        body = doc.find(XHTML + "body") if doc.tag == XHTML + "html" else None
        placements = []
        if body is not None:
            parents = {child: parent for parent in doc.iter() for child in parent}

            def visible(node):
                while node is not None:
                    if "hidden" in node.attrib or node.get("aria-hidden", "").strip().lower() == "true":
                        return False
                    node = parents.get(node)
                return True

            containers = body.findall(XHTML + "div") if opener else []
            stack = stacked_chapter_art(containers[0]) if len(containers) == 1 else None
            if stack is not None and (stack.heading.text or "").strip() == manifest["chapter_title"]:
                placements.append(stack.figure if all(visible(node) for node in (
                    stack.heading, stack.figure, stack.image, stack.caption, stack.body,
                )) else None)

            for parent in body.iter():
                if stack is not None and parent is stack.header:
                    continue
                children = list(parent)
                for idx, node in enumerate(children):
                    if opener:
                        classes = (node.get("class") or "").split()
                        if (node.tag not in (XHTML + "h1", XHTML + "h2")
                                or not {"chapter-title", "volume-title", "section-title"}.intersection(classes)
                                or list(node) or (node.text or "").strip() != manifest["chapter_title"]):
                            continue
                        candidate = children[idx + 1] if idx + 2 < len(children) else None
                        following = children[idx + 2] if candidate is not None else None
                        if (following is None or following.tag != XHTML + "div"
                                or "chapter-body" not in (following.get("class") or "").split()
                                or not visible(node) or not visible(candidate) or not visible(following)):
                            candidate = None
                        placements.append(candidate)
                    elif node.tag == XHTML + "p" and not list(node) and (node.text or "").strip() == manifest["after_paragraph"]:
                        placements.append(children[idx + 1] if idx + 1 < len(children) and visible(node) else None)
        figure = placements[0] if len(placements) == 1 else None
        if figure is None or figure.tag != XHTML + "figure" or not visible(figure):
            findings.append("figure-placement-mismatch")
        else:
            imgs, captions = figure.findall(XHTML + "img"), figure.findall(XHTML + "figcaption")
            if (len(imgs) != 1 or not visible(imgs[0])
                    or imgs[0].get("src") != src or imgs[0].get("alt") != manifest["alt"]):
                findings.append("figure-source-or-alt-mismatch")
            if (len(captions) != 1 or list(captions[0]) or not visible(captions[0])
                    or (captions[0].text or "").strip() != manifest["credit"]):
                findings.append("authored-credit-mismatch")
    except (OSError, ValueError, ET.ParseError, BadZipFile, RuntimeError, NotImplementedError):
        findings.append("unreadable-archive")
    result["ok"] = not findings
    return result


def unique_fields(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate declaration key")
        result[key] = value
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("epub", type=Path, help="local archive, at most 128 MiB")
    parser.add_argument("manifest", type=Path)
    parser.add_argument("evidence", type=Path)
    opts = parser.parse_args()
    try:
        with opts.manifest.open("rb") as stream:
            manifest = json.loads(bounded_read(stream, 16 * 1024), object_pairs_hook=unique_fields)
        with opts.evidence.open("rb") as stream:
            evidence = bounded_read(stream, 1024 * 1024)
        with opts.epub.open("rb") as stream:
            if os.fstat(stream.fileno()).st_size > 128 * 1024 * 1024:
                result = {"ok": False, "findings": ["archive-too-large"],
                          "scope": "bytes-and-authored-markup", "publication_approved": False}
            else:
                result = check(stream, evidence, manifest)
    except (OSError, ValueError):
        result = {"ok": False, "findings": ["unreadable-declaration-or-evidence"],
                  "scope": "bytes-and-authored-markup", "publication_approved": False}
    print(json.dumps(result))
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
