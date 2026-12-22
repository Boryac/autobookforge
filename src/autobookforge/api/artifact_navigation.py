"""Static exact-snapshot EPUB 3 TOC targets; not reader or conformance approval."""
from collections import Counter
import posixpath

from .artifact_spine import (
    ArtifactSpineError, _OPF, _XHTML, _SPINE_LIMIT, _SPINE_XML_LIMIT,
    _local_path, _open_epub_package, _read_xml,
)

_EPUB_TYPE = "{http://www.idpf.org/2007/ops}type"
_XML_ID = "{http://www.w3.org/XML/1998/namespace}id"
_LINK_LIMIT = 2048


def _exact_target(nav_member, href):
    if (not isinstance(href, str) or not href or len(href) > 1024
        or any(c in href for c in "\\:%?") or href.count("#") > 1
        or any(ord(c) <= 32 or ord(c) == 127 for c in href)):
        raise ArtifactSpineError("Unsupported TOC target.")
    path, sep, fragment = href.partition("#")
    if path.startswith("/") or (sep and not fragment):
        raise ArtifactSpineError("Unsupported TOC target.")
    target = posixpath.normpath(posixpath.join(posixpath.dirname(nav_member), path)) if path else nav_member
    return _local_path(target), fragment


def inspect_epub_toc(payload: bytes, expected_sha256: str):
    """Check one explicit TOC against exact local XHTML-spine paths and IDs."""
    checked = 0
    findings = set()
    try:
        with _open_epub_package(payload, expected_sha256) as (archive, members, package, opf):
            manifests = opf.findall(_OPF + "manifest")
            spines = opf.findall(_OPF + "spine")
            if len(manifests) != 1 or len(spines) != 1:
                raise ArtifactSpineError("Ambiguous package structure.")
            items = {}
            for item in manifests[0].findall(_OPF + "item"):
                key = item.get("id")
                if not key or key in items:
                    raise ArtifactSpineError("Ambiguous manifest identifier.")
                items[key] = item
            nav_items = [item for item in items.values() if "nav" in item.get("properties", "").split()]
            if len(nav_items) != 1 or nav_items[0].get("media-type") != "application/xhtml+xml":
                raise ArtifactSpineError("Requires one EPUB 3 XHTML navigation item.")
            nav_member, _ = _exact_target(package, nav_items[0].get("href", ""))
            if "#" in nav_items[0].get("href", ""):
                raise ArtifactSpineError("Unsupported navigation resource.")
            nav, size = _read_xml(archive, members, nav_member, allow_html_doctype=True)
            if nav.tag != _XHTML + "html" or nav.find(".//" + _XHTML + "base") is not None:
                raise ArtifactSpineError("Unsupported XHTML path base or root.")
            sections = [element for element in nav.iter(_XHTML + "nav")
                        if "toc" in element.get(_EPUB_TYPE, "").split()]
            if len(sections) != 1:
                raise ArtifactSpineError("Requires one explicit EPUB 3 TOC.")
            links = list(sections[0].iter(_XHTML + "a"))
            if not 0 < len(links) <= _LINK_LIMIT:
                raise ArtifactSpineError("Missing or oversized TOC link list.")
            spine = spines[0].findall(_OPF + "itemref")
            if not 0 < len(spine) <= _SPINE_LIMIT:
                raise ArtifactSpineError("Unsupported spine length.")
            xhtml_members = set()
            for row in spine:
                item = items.get(row.get("idref"))
                if item is None:
                    raise ArtifactSpineError("Unresolved spine item.")
                if item.get("media-type") == "application/xhtml+xml":
                    href = item.get("href", "")
                    target, _ = _exact_target(package, href)
                    if "#" in href or target in xhtml_members:
                        raise ArtifactSpineError("Ambiguous XHTML spine member.")
                    xhtml_members.add(target)

            seen_documents = {}
            for link in links:
                try:
                    target, fragment = _exact_target(nav_member, link.get("href"))
                except ArtifactSpineError:
                    findings.add("unsupported-toc-target")
                    continue
                checked += 1
                if target not in xhtml_members:
                    findings.add("toc-target-not-in-xhtml-spine")
                    continue
                if target not in seen_documents:
                    member = members.get(target)
                    if member is None or size + member.file_size > _SPINE_XML_LIMIT:
                        raise ArtifactSpineError("Missing or oversized referenced XHTML.")
                    document, document_size = _read_xml(archive, members, target, allow_html_doctype=True)
                    if document.tag != _XHTML + "html":
                        raise ArtifactSpineError("Invalid target XHTML root.")
                    size += document_size
                    seen_documents[target] = Counter(
                        anchor for element in document.iter()
                        for anchor in set(filter(None, (element.get("id"), element.get(_XML_ID))))
                    )
                if fragment and seen_documents[target][fragment] != 1:
                    findings.add("missing-or-ambiguous-toc-fragment")
    except ArtifactSpineError:
        findings.add("package-outside-toc-probe-scope-or-unreadable")
    return {"ok": not findings, "checked": checked, "findings": sorted(findings)}
