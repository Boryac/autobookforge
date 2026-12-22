"""Scoped static accessibility advisories for one exact verified EPUB."""
from collections import Counter
import posixpath
import re
from urllib.parse import urlsplit

from .artifact_spine import ArtifactSpineError, visit_epub_documents

_DC = "{http://purl.org/dc/elements/1.1/}"
_XHTML = "{http://www.w3.org/1999/xhtml}"
_XML_LANG = '{http://www.w3.org/XML/1998/namespace}lang'
_LANGUAGE_SHAPE = re.compile(r"[A-Za-z]{2,8}(?:-[A-Za-z0-9]{1,8}){0,8}")
_MAX_NODES = 100_000
_MAX_REFERENCES = 8_192
_LOCATION_LIMIT = 8
_LOCATION_TAGS = {"a","img","table","h1","h2","h3","h4","h5","h6"}
_LABEL_CHILDREN = {"span","p","b","strong","i","em","u","small","s","abbr","cite","q","code","sup","sub","br","img"}
_TABLE_ROWS = {_XHTML+"thead", _XHTML+"tbody", _XHTML+"tfoot"}
_TABLE_CELLS = {_XHTML+"td", _XHTML+"th"}


def _hidden(node):
    return "hidden" in node.attrib or node.get("aria-hidden", "").lower() == "true"


def _local_tag(node):
    return node.tag.removeprefix(_XHTML) if node.tag.startswith(_XHTML) else ""


def _label_signal(root, *, attribute_labels=False):
    if attribute_labels and root.get("aria-labelledby", "").strip():
        return "not_checked"
    if attribute_labels and root.get("aria-label", "").strip():
        return "pass"
    uncertain = bool(attribute_labels and root.get("title", "").strip())
    stack = [(root, 0)]
    count = 0
    while stack:
        node, depth = stack.pop()
        count += 1
        if count > 512 or depth > 32:
            return "not_checked"
        if node is not root and _hidden(node):
            continue
        kind = _local_tag(node)
        if node is not root and kind not in _LABEL_CHILDREN:
            uncertain = True
            continue
        if node.get("style", "").strip():
            uncertain = True
            continue
        if attribute_labels and kind == "img" and node.get("role", "").lower() not in {"presentation","none"}:
            if node.get("alt", "").strip():
                return "pass"
        if (node.text or "").strip() or any((child.tail or "").strip() for child in node):
            return "pass"
        stack.extend((child, depth+1) for child in reversed(node))
    return "not_checked" if uncertain else "hold"


def _table_signal(table):
    role = table.get("role", "").strip().lower()
    if role in {"presentation","none"}:
        return None
    children = [child for child in table if not _hidden(child)]
    sections = [child for child in children if child.tag in _TABLE_ROWS]
    rows = [child for child in children if child.tag == _XHTML+"tr"]
    for section in sections:
        rows.extend(row for row in section if row.tag == _XHTML+"tr" and not _hidden(row))
    captions = [child for child in children if child.tag == _XHTML+"caption"]
    if len(rows) > 256 or len(captions) > 1 or any(len(row)>32 for row in rows):
        return "not_checked"
    has_header = any(cell.tag == _XHTML+"th" or cell.get("role","").lower() in {"rowheader","columnheader"}
                     for row in rows for cell in row if cell.tag in _TABLE_CELLS and not _hidden(cell)
                     and cell.get("role","").lower() not in {"presentation","none"})
    native_head = any(node.tag == _XHTML+"thead" for node in sections)
    data_signalled = (role in {"table","grid","treegrid"} or "abf-reference-table" in table.get("class","").split()
                      or native_head or has_header or bool(captions))
    if not data_signalled:
        return "not_checked"
    if not has_header or not captions:
        return "hold"
    return _label_signal(captions[0])


def _finding(rule, location):
    rule["findings"] += 1
    if len(rule["locations"]) < _LOCATION_LIMIT:
        rule["locations"].append(location)
    else:
        rule["locations_truncated"] = True


def _spine_location(spine, tag, occurrence):
    return {"scope": "spine", "spine_ordinal": spine, "tag": tag, "tag_ordinal": occurrence}


def _observe_signal(rule, state, location):
    if state == "not_checked":
        rule["not_checked"] += 1
    elif state is not None:
        rule["examined"] += 1
        if state == "hold":
            _finding(rule, location)


def advise_epub_accessibility(payload: bytes, expected_sha256: str) -> dict:
    rules = {key: {"id": key, "examined": 0, "findings": 0, "not_checked": 0,
                   "locations": [], "locations_truncated": False} for key in (
        "package_primary_language", "meaningful_image_alt", "heading_level_steps", "local_fragment_targets",
        "actionable_link_label", "semantic_table_structure",
    )}
    targets = {}
    links = []
    nodes = 0

    def observe(member, document):
        nonlocal nodes
        if member is None:
            lang = rules["package_primary_language"]
            primary = document.find(_DC + "language")
            lang["examined"] = 1
            if primary is None or len(primary) or not _LANGUAGE_SHAPE.fullmatch((primary.text or "").strip()):
                _finding(lang, {"scope": "package_metadata"})
            return
        ids = targets[member] = Counter()
        spine = len(targets)
        occurrences = Counter()
        heading = None
        body = document.find(_XHTML + "body")
        stack = [(body, False, 0)]
        while stack:
            element, hidden, depth = stack.pop()
            nodes += 1
            if nodes > _MAX_NODES or depth > 64:
                raise ArtifactSpineError("Accessibility advisory outside structural budget.")
            if element.get("id"):
                ids[element.get("id")] += 1
            hidden = hidden or _hidden(element)
            tag = _local_tag(element)
            if tag in _LOCATION_TAGS:
                occurrences[tag] += 1
            if not hidden:
                if tag == "img" and element.get("role", "").lower() not in {"presentation", "none"}:
                    rule = rules["meaningful_image_alt"]
                    rule["examined"] += 1
                    if not element.get("alt", "").strip():
                        _finding(rule, _spine_location(spine, tag, occurrences[tag]))
                if tag in {"h1", "h2", "h3", "h4", "h5", "h6"}:
                    rule = rules["heading_level_steps"]
                    rule["examined"] += 1
                    level = int(tag[1])
                    if heading is not None and level > heading + 1:
                        _finding(rule, _spine_location(spine, tag, occurrences[tag]))
                    heading = level
                href = element.get("href") if tag == "a" else None
                if href and href.strip():
                    _observe_signal(rules["actionable_link_label"], _label_signal(element, attribute_labels=True),
                                    _spine_location(spine, tag, occurrences[tag]))
                if tag == "table":
                    _observe_signal(rules["semantic_table_structure"], _table_signal(element),
                                    _spine_location(spine, tag, occurrences[tag]))
                if href and "#" in href:
                    if len(links) >= _MAX_REFERENCES:
                        raise ArtifactSpineError("Accessibility advisory outside link budget.")
                    links.append((member, href, spine, occurrences[tag]))
            stack.extend((child, hidden, depth + 1) for child in reversed(element))

    visit_epub_documents(payload, expected_sha256, observe)
    fragment = rules["local_fragment_targets"]
    for source, href, spine, occurrence in links:
        if len(href) > 512 or any(ord(c) < 32 or ord(c) == 127 for c in href):
            fragment["not_checked"] += 1
            continue
        try:
            parsed = urlsplit(href)
        except ValueError:
            fragment["not_checked"] += 1
            continue
        if parsed.scheme or parsed.netloc or not parsed.fragment:
            continue
        if parsed.query or (parsed.path and parsed.path.startswith("/")) or any(c in href for c in "%\\"):
            fragment["not_checked"] += 1
            continue
        target = (posixpath.normpath(posixpath.join(posixpath.dirname(source), parsed.path))
                  if parsed.path else source)
        ids = targets.get(target)
        if ids is None:
            fragment["not_checked"] += 1
            continue
        fragment["examined"] += 1
        if ids[parsed.fragment] != 1:
            _finding(fragment, _spine_location(spine, "a", occurrence))

    checks = list(rules.values())
    for check in checks:
        check["state"] = "hold" if check["findings"] or check["not_checked"] else "pass"
    return {"schema": "autobookforge.epub-accessibility-advisory.v1", "sha256": expected_sha256,
            "bytes": len(payload), "spine_documents": len(targets), "checks": checks,
            "state": "hold" if any(row["state"] == "hold" for row in checks) else "pass"}


def advise_epub_spine_language(payload: bytes, expected_sha256: str) -> dict:
    """Check authored language declarations on verified spine XHTML roots only."""
    rule = {"id": "spine_document_language", "examined": 0, "findings": 0,
            "not_checked": 0, "locations": [], "locations_truncated": False}

    def observe(member, document):
        if member is None:
            return
        rule["examined"] += 1
        declarations = [document.attrib[name] for name in ("lang", _XML_LANG) if name in document.attrib]
        if (not declarations or any(not _LANGUAGE_SHAPE.fullmatch(value) for value in declarations)
            or len({value.lower() for value in declarations}) != 1):
            _finding(rule, _spine_location(rule["examined"], "html", 1))

    visit_epub_documents(payload, expected_sha256, observe)
    rule["state"] = "hold" if rule["findings"] else "pass"
    return {"schema": "autobookforge.epub-spine-language-advisory.v1", "sha256": expected_sha256,
            "bytes": len(payload), "spine_documents": rule["examined"], "checks": [rule],
            "state": rule["state"], "accessibility_certified": False}
