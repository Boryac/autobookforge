"""Audit explicit static EPUB page navigation in one exact local archive."""
from __future__ import annotations

import argparse
from collections import Counter
import json
from pathlib import Path
import posixpath
from urllib.parse import urlsplit

from archive_epub_delivery import _local
from autobookforge.api.artifact_accessibility import _label_signal
from autobookforge.api.artifact_receipt import read_epub_snapshot
from autobookforge.api.artifact_spine import (
    ArtifactSpineError, _local_path, _open_epub_package, _read_xml, visit_epub_documents,
)

_OPF = "{http://www.idpf.org/2007/opf}"
_XHTML = "{http://www.w3.org/1999/xhtml}"
_EPUB_TYPE = "{http://www.idpf.org/2007/ops}type"
_ENTRIES = 2048
_FINDINGS = 32
_DOCUMENT_NODES = 100000


def _target(nav_name, href):
    if (not href or len(href) > 512 or any(c in href for c in "%\\")
            or any(ord(c) <= 32 or ord(c) == 127 for c in href)):
        return None
    try:
        parsed = urlsplit(href)
        if parsed.scheme or parsed.netloc or parsed.query or not parsed.fragment or parsed.path.startswith("/"):
            return None
        member = _local_path(posixpath.normpath(posixpath.join(posixpath.dirname(nav_name), parsed.path))
                             if parsed.path else nav_name)
        return member, parsed.fragment
    except ValueError:
        return None


def inspect_page_navigation(payload: bytes, expected_sha256: str) -> dict:
    report = {"schema": "autobookforge.epub-page-navigation.v1", "sha256": expected_sha256,
              "bytes": len(payload), "checked": 0, "findings": [], "finding_count": 0,
              "accessibility_certified": False}

    def finding(reason, ordinal=None):
        report["finding_count"] += 1
        if len(report["findings"]) < _FINDINGS:
            report["findings"].append({"code": reason, **({"entry": ordinal} if ordinal is not None else {})})

    def result(state):
        return {**report, "state": state, "findings_truncated": report["finding_count"] > _FINDINGS}

    with _open_epub_package(payload, expected_sha256) as (archive, members, package, opf):
        manifest = opf.findall(_OPF + "manifest")
        if len(manifest) != 1:
            raise ArtifactSpineError("EPUB requires one package manifest.")
        items = [item for item in manifest[0].findall(_OPF + "item")
                 if "nav" in item.get("properties", "").split()]
        if len(items) != 1 or items[0].get("media-type") != "application/xhtml+xml":
            raise ArtifactSpineError("EPUB requires one supported navigation document.")
        nav_name = posixpath.join(posixpath.dirname(package), _local_path(items[0].get("href", "")))
        nav_doc, _ = _read_xml(archive, members, nav_name, allow_html_doctype=True)
        body = nav_doc.find(_XHTML + "body")
        if nav_doc.tag != _XHTML + "html" or body is None:
            raise ArtifactSpineError("EPUB navigation document must be XHTML.")
        lists = [nav for nav in body.iter(_XHTML + "nav") if "page-list" in nav.get(_EPUB_TYPE, "").split()]
        if not lists:
            return result("not_declared")
        if len(lists) != 1:
            finding("duplicate_page_list")
            return result("hold")
        ordered = list(lists[0].iter(_XHTML + "ol"))
        if len(ordered) != 1 or not 1 <= len(ordered[0]) <= _ENTRIES or any(
            item.tag != _XHTML + "li" or len(item) != 1 or item[0].tag != _XHTML + "a"
            for item in ordered[0]
        ):
            finding("unsupported_list_shape")
            return result("hold")
        references, wanted = [], {}
        for ordinal, item in enumerate(ordered[0], 1):
            link = item[0]
            if _label_signal(link, attribute_labels=True) != "pass":
                finding("missing_label", ordinal)
            target = _target(nav_name, link.get("href"))
            if target is None:
                finding("unsupported_target", ordinal)
                continue
            member, fragment = target
            references.append((ordinal, member, fragment))
            wanted.setdefault(member, set()).add(fragment)

    resolved, counts = {}, Counter()
    spine_index = nodes = 0

    def visit(member, root):
        nonlocal spine_index, nodes
        if member is None:
            return
        spine_index += 1
        if member not in wanted:
            return
        stack = [(root, False, False, 0)]
        while stack:
            element, ancestor_hidden, ancestor_body, depth = stack.pop()
            nodes += 1
            if nodes > _DOCUMENT_NODES or depth > 64:
                raise ArtifactSpineError("EPUB page navigation exceeds the structural budget.")
            in_body = ancestor_body or element.tag == _XHTML + "body"
            hidden = ancestor_hidden or "hidden" in element.attrib or element.get("aria-hidden", "").lower() == "true"
            anchor = element.get("id")
            if anchor in wanted[member]:
                key = member, anchor
                counts[key] += 1
                if in_body and element.tag.startswith(_XHTML):
                    status = ("hidden_target" if hidden else "pass" if
                              ("pagebreak" in element.get(_EPUB_TYPE, "").split()
                               or element.get("role") == "doc-pagebreak") else "unmarked_target")
                    resolved[key] = (spine_index, nodes), status
            stack.extend((child, hidden, in_body, depth + 1) for child in reversed(element))

    visit_epub_documents(payload, expected_sha256, visit)
    previous, seen = None, set()
    for ordinal, member, anchor in references:
        key = member, anchor
        if key in seen:
            finding("duplicate_destination", ordinal)
            continue
        seen.add(key)
        if counts[key] > 1:
            finding("ambiguous_target", ordinal)
            continue
        if key not in resolved:
            finding("missing_target", ordinal)
            continue
        point, status = resolved[key]
        report["checked"] += 1
        if status != "pass":
            finding(status, ordinal)
        if previous is not None and point <= previous:
            finding("reading_order", ordinal)
        previous = point
    return result("hold" if report["finding_count"] else "pass")


def main(argv=None):
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("epub", type=Path)
    cli.add_argument("--sha256", required=True)
    args = cli.parse_args(argv)
    try:
        raw = read_epub_snapshot(_local(args.epub), "offline", args.sha256)
        report = inspect_page_navigation(raw, args.sha256)
    except (ValueError, OSError):
        print('{"state":"unavailable","accessibility_certified":false}')
        return 2
    print(json.dumps(report))
    return 1 if report["state"] == "hold" else 0


if __name__ == "__main__":
    raise SystemExit(main())
