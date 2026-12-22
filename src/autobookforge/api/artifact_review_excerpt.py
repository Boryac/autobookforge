"""Inert offline review HTML containing one explicitly selected plain paragraph."""
from hashlib import sha256
from html import escape
import re
import unicodedata

from .artifact_spine import ArtifactSpineError, _local_path, _open_epub_package, _read_xml

_HTML = "{http://www.w3.org/1999/xhtml}"
_OPF = "{http://www.idpf.org/2007/opf}"
_ORDINARY_INDENT = {"abf-indent-space", "abf-indent-css", "abf-indent-spacing"}
_WRAPPER_EXTRAS = {"abf-vertical", "abf-chapter-opener"}
_MAX_PARAGRAPH = 4096
_REVIEW_CSP = "default-src 'none'; base-uri 'none'; form-action 'none'"


def _eligible_container(node):
    return ("hidden" not in node.attrib and "style" not in node.attrib
            and node.get("aria-hidden", "").strip().lower() != "true")


def _one_document(payload, expected, ordinal, *, with_pin=False):
    with _open_epub_package(payload, expected) as (archive, members, package, opf):
        manifests, spines = opf.findall(_OPF + "manifest"), opf.findall(_OPF + "spine")
        if len(manifests) != 1 or len(spines) != 1:
            raise ArtifactSpineError("Unsupported review package structure.")
        rows = spines[0].findall(_OPF + "itemref")
        if not 1 <= ordinal <= len(rows) <= 256:
            raise ArtifactSpineError("Review chapter not found.")
        picked = rows[ordinal-1]
        ident = picked.get("idref")
        declarations = manifests[0].findall(_OPF + "item")
        candidates = [item for item in declarations if item.get("id") == ident]
        if (not ident or len(candidates) != 1 or sum(row.get("idref") == ident for row in rows) != 1
                or picked.get("linear", "yes") != "yes"):
            raise ArtifactSpineError("Ambiguous or nonlinear review chapter.")
        item = candidates[0]
        if item.get("media-type") != "application/xhtml+xml" or "nav" in item.get("properties", "").split():
            raise ArtifactSpineError("Not an ordinary review chapter.")
        relative = _local_path(item.get("href", ""))
        if sum(_local_path(entry.get("href", "")) == relative for entry in declarations) != 1:
            raise ArtifactSpineError("Ambiguous review chapter member.")
        prefix = package.rpartition("/")[0]
        member = f"{prefix}/{relative}" if prefix else relative
        document, _ = _read_xml(archive, members, member, allow_html_doctype=True)
        if with_pin:
            return document, sha256(archive.read(members[member])).hexdigest()
        return document


def _select_text(doc, expected):
    bodies = doc.findall(_HTML + "body")
    if doc.tag != _HTML + "html" or len(bodies) != 1 or not _eligible_container(doc):
        raise ArtifactSpineError("Not an ordinary XHTML chapter.")
    body = bodies[0]
    groups = []
    for wrapper in body:
        tokens = set(wrapper.get("class", "").split())
        if (wrapper.tag == _HTML + "div" and tokens <= _ORDINARY_INDENT | _WRAPPER_EXTRAS
                and len(tokens & _ORDINARY_INDENT) == 1 and _eligible_container(wrapper)):
            groups.extend(node for node in wrapper if node.tag == _HTML + "div" and node.get("class") == "chapter-body")
    if len(groups) != 1 or not _eligible_container(body) or not _eligible_container(groups[0]):
        raise ArtifactSpineError("Review only accepts one ordinary visible chapter body.")
    plain = {node for node in groups[0] if node.tag == _HTML + "p" and not node.attrib and not len(node)}
    if sum(1 for _ in doc.iter()) > 8000:
        raise ArtifactSpineError("Review chapter exceeds its bounded scope.")
    paragraphs = list(doc.iter(_HTML + "p"))
    if len(paragraphs) > 256:
        raise ArtifactSpineError("Review chapter exceeds its paragraph limit.")
    matches = []
    for node in paragraphs:
        pieces, char_count = [], 0
        for part in node.itertext():
            char_count += len(part)
            if char_count > _MAX_PARAGRAPH:
                break
            pieces.append(part)
        if 0 < char_count <= _MAX_PARAGRAPH and (literal := "".join(pieces)).strip():
            data = literal.encode("utf-8")
            if len(data) <= _MAX_PARAGRAPH and sha256(data).hexdigest() == expected:
                matches.append((node, literal))
    if (len(matches) != 1 or matches[0][0] not in plain or
            any(unicodedata.category(char) in {"Cc","Cf","Cs"} for char in matches[0][1])):
        raise ArtifactSpineError("Selected paragraph is missing, hidden, rich or ambiguous.")
    node, literal = matches[0]
    return literal, paragraphs.index(node) + 1


def _read_selected_paragraph(payload, expected_sha256, ordinal, paragraph_sha256):
    if (type(ordinal) is not int or not 1 <= ordinal <= 256
            or not isinstance(paragraph_sha256, str) or re.fullmatch("[a-f0-9]{64}", paragraph_sha256) is None):
        raise ArtifactSpineError("Invalid review excerpt selection.")

    document = _one_document(payload, expected_sha256, ordinal)
    literal, position = _select_text(document, paragraph_sha256)
    return document, literal, position


def make_epub_review_selection(payload, expected_sha256, ordinal, paragraph_sha256):
    document, literal, position = _read_selected_paragraph(payload, expected_sha256, ordinal, paragraph_sha256)
    title = document.findtext(_HTML + "head/" + _HTML + "title", "").strip()
    if (not 0 < len(title) <= 160 or literal.strip() != literal
            or any(unicodedata.category(char) in {"Cc", "Cf", "Cs"} for char in title)):
        raise ArtifactSpineError("Selected title or paragraph cannot enter the native selection.")
    return {"schema": "autobookforge.epub-review-selection-proof.v1", "sha256": expected_sha256,
            "bytes": len(payload), "ordinal": ordinal, "paragraph_sha256": paragraph_sha256,
            "title_sha256": sha256(title.encode("utf-8")).hexdigest(), "paragraph_ordinal": position}


def make_epub_review_excerpt(payload, expected_sha256, ordinal, paragraph_sha256):
    _, literal, _ = _read_selected_paragraph(payload, expected_sha256, ordinal, paragraph_sha256)
    html = ("<!doctype html><html lang=\"zh\"><head><meta charset=\"utf-8\">"
            f'<meta http-equiv="Content-Security-Policy" content="{_REVIEW_CSP}">'
            "<title>公开段落审阅</title></head><body><main><h1>公开段落审阅</h1>"
            "<p>仅供审阅这一段文字，不代表全书、原版排版或发布审批。</p>"
            f"<section><h2>选段</h2><p>{escape(literal, quote=True)}</p></section>"
            "<section><h2>反馈提示</h2><ul><li>语意是否清楚？</li>"
            "<li>是否有错字、标点问题或需要核实的事实？</li>"
            "<li>请在你和作者约定的渠道回复，不要在此文件中填写个人信息。</li></ul></section>"
            f"<p>选段 SHA-256：<code>{paragraph_sha256}</code></p>"
            "</main></body></html>")
    return {"schema": "autobookforge.epub-review-excerpt-html.v1", "sha256": expected_sha256, "bytes": len(payload),
            "ordinal": ordinal, "paragraph_sha256": paragraph_sha256, "html": html}
