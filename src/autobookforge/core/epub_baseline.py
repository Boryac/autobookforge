"""Compare bounded EPUBs for declared-spine text and selected semantic structures."""
from __future__ import annotations

from hashlib import sha256
from io import BytesIO
import json
import stat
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

MAX_ARCHIVE = 32 * 1024 * 1024
MAX_XML = 8 * 1024 * 1024
MAX_MEMBER = 1024 * 1024
MAX_IMAGE = 4 * 1024 * 1024
MAX_IMAGE_TOTAL = 16 * 1024 * 1024
IMAGE_MAGIC = {"image/png": b"\x89PNG\r\n\x1a\n", "image/jpeg": b"\xff\xd8\xff"}
EPUB_TYPE = "{http://www.idpf.org/2007/ops}type"
XML_BASE = "{http://www.w3.org/XML/1998/namespace}base"


XML_LANG = "{http://www.w3.org/XML/1998/namespace}lang"
LOCALE_ATTRS = ("lang", XML_LANG, "dir")
NATIVE_STRUCTURES = {
    "table": (), "caption": (), "colgroup": ("span",), "col": ("span",),
    "thead": (), "tbody": (), "tfoot": (), "tr": (),
    "th": ("scope", "rowspan", "colspan", "headers", "abbr"),
    "td": ("rowspan", "colspan", "headers"),
    "ol": ("start", "type"), "ul": (), "li": ("value",),
    "dl": (), "dt": (), "dd": (),
    "details": ("name",), "summary": (), "figure": (), "figcaption": (),
    "bdi": (), "bdo": (), "wbr": (),
}
STRUCTURAL_ACCESSIBILITY = ("role", "aria-label", "aria-labelledby", "aria-describedby")
BOOLEAN_STRUCTURE_ATTR = {"ol": "reversed", "details": "open"}


def declared_locale(node):
    return tuple((key, node.get(key)) for key in LOCALE_ATTRS if key in node.attrib)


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
        image_manifest = {}
        for item in package.findall(f"{OPF}manifest/{OPF}item"):
            key = item.get("id")
            require(key and key not in items, "missing or duplicate manifest ID")
            items[key] = item
            asset = local_path(opf, item.get("href", ""))
            if asset:
                image_manifest.setdefault(asset, []).append(item.get("media-type"))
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
            documents[path] = (len(documents), body, anchors, entry.get("linear", "yes"), declared_locale(root))

        def target(path, href):
            parsed = urlsplit(href)
            if parsed.scheme in {"http", "https", "mailto"}:
                return ("external", href)
            require(not parsed.scheme and not parsed.netloc and not parsed.query
                    and not any(c in href for c in "%\\?"), "unsupported link target")
            dest = local_path(path, parsed.path) if parsed.path else path
            require(dest in documents, "link resolves outside the XHTML spine")
            ordinal, _, anchors, _, _ = documents[dest]
            require(not parsed.fragment or parsed.fragment in anchors, "missing fragment target")
            return ("spine", ordinal, parsed.fragment)

        image_remaining = MAX_IMAGE_TOTAL
        image_cache = {}
        image_references = 0

        def image_signature(path, src):
            nonlocal image_remaining, image_references
            image_references += 1
            require(image_references <= 512, "image reference count budget")
            dest = local_path(path, src)
            types = image_manifest.get(dest, [])
            require(dest and dest in members and len(types) == 1 and types[0] in IMAGE_MAGIC,
                    "missing, remote, ambiguous or unsupported referenced image")
            if dest not in image_cache:
                require(len(image_cache) < 128, "unique image count budget")
                media_type = types[0]
                info = archive.getinfo(dest)
                limit = min(MAX_IMAGE, image_remaining)
                require(0 < info.file_size <= limit and not stat.S_ISLNK(info.external_attr >> 16),
                        "referenced image byte budget or type")
                with archive.open(info) as stream:
                    data = stream.read(limit + 1)
                require(len(data) <= limit and data.startswith(IMAGE_MAGIC[media_type]),
                        "referenced image differs from declared type or exceeds budget")
                image_remaining -= len(data)
                image_cache[dest] = (media_type, sha256(data).hexdigest())
            return image_cache[dest]

        result = []
        for path, (_, body, _, linear, root_locale) in documents.items():
            offset = 0
            text_hash = sha256()
            semantic_hash = sha256()
            images = []

            def event(*values):
                semantic_hash.update(json.dumps(values, ensure_ascii=False, separators=(",", ":")).encode())
                # JSON escapes line breaks, making this event stream unambiguous.
                semantic_hash.update(b"\n")

            if root_locale:
                event("document-locale", root_locale)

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
                require(kind != "picture" and "srcset" not in node.attrib, "responsive image source outside the probe")
                if kind == "img":
                    images.append(image_signature(path, node.get("src", "")))
                if kind == "style":
                    return
                if node.get("id") is not None or "hidden" in node.attrib or node.get("aria-hidden") is not None:
                    event("anchor-or-visibility", start, node.get("id"), "hidden" in node.attrib, node.get("aria-hidden"))
                locale = declared_locale(node)
                if locale:
                    event("locale-enter", start, locale)
                structural = kind in NATIVE_STRUCTURES
                if structural:
                    fields = NATIVE_STRUCTURES[kind] + STRUCTURAL_ACCESSIBILITY
                    attributes = [(key, node.get(key)) for key in fields if key in node.attrib]
                    flag = BOOLEAN_STRUCTURE_ATTR.get(kind)
                    if flag is not None and flag in node.attrib:
                        attributes.append((flag, True))
                    event("native-enter", kind, start, attributes)
                add_text(node.text)
                for child in node:
                    walk(child, depth + 1)
                    add_text(child.tail)
                if kind == "a" and "href" in node.attrib:
                    event("a", start, offset, node.get(EPUB_TYPE), target(path, node.get("href")))
                elif kind in {"h1", "h2", "h3", "h4", "h5", "h6", "br", "img", "ruby"} or node.get(EPUB_TYPE):
                    event(kind, start, offset, node.get(EPUB_TYPE), node.get("alt") if kind == "img" else None)
                if structural:
                    event("native-leave", kind, offset)
                if locale:
                    event("locale-leave", offset)

            walk(body, 0)
            result.append((linear, text_hash.hexdigest(), semantic_hash.hexdigest(), images))
        return result


def compare(baseline: bytes, candidate: bytes) -> dict:
    result = {"state": "unverifiable", "baseline_sha256": sha256(baseline).hexdigest(),
              "candidate_sha256": sha256(candidate).hexdigest(), "findings": [], "images": {"state": "unverifiable"}}
    signatures = []
    for side, artifact in (("baseline", baseline), ("candidate", candidate)):
        try:
            signatures.append(signature(artifact))
        except (BadZipFile, ValueError, ET.ParseError, OSError, RuntimeError, NotImplementedError) as error:
            result["findings"].append({"side": side, "reason": str(error) if type(error) is ValueError else "invalid or unsupported EPUB"})
    if len(signatures) != 2:
        return result
    before, after = signatures
    before_images = [row[3] for row in before]
    after_images = [row[3] for row in after]
    result["images"] = {"state": "unchanged" if before_images == after_images else "changed",
                        "baseline_spine": before_images, "candidate_spine": after_images}
    if len(before) != len(after):
        result["findings"].append({"reason": "spine document count changed"})
    for ordinal, (old, new) in enumerate(zip(before, after), 1):
        for index, reason in enumerate(("spine linearity changed", "exact body text changed",
                                        "checked semantics or links changed", "referenced image bytes, type or order changed")):
            if old[index] != new[index]:
                result["findings"].append({"spine_ordinal": ordinal, "reason": reason})
    result["state"] = "changed" if result["findings"] else "matched_scope"
    return result
