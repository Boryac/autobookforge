"""Index a bounded immutable EPUB snapshot without extracting or rendering it."""
from contextlib import contextmanager
from hashlib import sha256
from io import BytesIO
import re
import struct
from xml.etree import ElementTree as ET
from zipfile import BadZipFile, ZipFile

from .artifact_receipt import EPUB_RECEIPT_LIMIT

_MEMBER_LIMIT = 4096
_SPINE_LIMIT = 256
_XML_LIMIT = 512 * 1024
_SPINE_XML_LIMIT = 8 * 1024 * 1024
_CONTAINER = "{urn:oasis:names:tc:opendocument:xmlns:container}"
_OPF = "{http://www.idpf.org/2007/opf}"
_XHTML = "{http://www.w3.org/1999/xhtml}"
_XML_BASE = "{http://www.w3.org/XML/1998/namespace}base"


class ArtifactSpineError(ValueError):
    pass


def _local_path(value: str) -> str:
    if (not value or len(value) > 512 or any(c in value for c in "\\:%?#")
        or any(ord(c) < 32 or ord(c) == 127 for c in value)
        or any(part in {"", ".", ".."} for part in value.split("/"))):
        raise ArtifactSpineError("Nonlocal or unsupported EPUB member path.")
    return value


def _read_xml(archive, members, name, *, allow_html_doctype=False):
    entry = members.get(name)
    if entry is None or entry.is_dir() or not 0 < entry.file_size <= _XML_LIMIT:
        raise ArtifactSpineError("Missing or oversized EPUB XML member.")
    try:
        with archive.open(entry) as stream:
            data = stream.read(_XML_LIMIT + 1)
        if len(data) != entry.file_size:
            raise ArtifactSpineError("EPUB XML size changed or exceeded limit.")
        xml = data.decode("utf-8-sig")
        if allow_html_doctype:
            xml = re.sub(r"<!DOCTYPE\s+html\s*>", "", xml, count=1, flags=re.I)
        if re.search(r"<!\s*(?:DOCTYPE|ENTITY)\b", xml, re.I) or "\0" in xml:
            raise ArtifactSpineError("EPUB XML declarations are unsupported.")
        root = ET.fromstring(xml)
        if any(_XML_BASE in elem.attrib for elem in root.iter()):
            raise ArtifactSpineError("Overridden EPUB XML path bases are unsupported.")
        return root, len(data)
    except (UnicodeError, ET.ParseError) as exc:
        raise ArtifactSpineError("Malformed EPUB XML.") from exc


def _title(document):
    value = document.findtext(_XHTML + "head/" + _XHTML + "title", "").strip()
    return value[:160]


def _bound_central_directory(payload):
    tail = payload.rfind(b"PK\x05\x06", max(0, len(payload) - 65557))
    if tail < 0 or len(payload) - tail < 22:
        raise ArtifactSpineError("Unreadable EPUB archive directory.")
    disk, central_disk, here, total, size, offset, comment = struct.unpack_from("<4H2LH", payload, tail + 4)
    if (disk or central_disk or here != total or not 0 < total <= _MEMBER_LIMIT
        or size > 1024 * 1024 or offset + size != tail or tail + 22 + comment != len(payload)):
        raise ArtifactSpineError("Unsupported or oversized EPUB archive directory.")
    return total


@contextmanager
def _open_epub_package(payload: bytes, expected_sha256: str):
    if not isinstance(payload, bytes) or not 0 < len(payload) <= EPUB_RECEIPT_LIMIT:
        raise ArtifactSpineError("Missing or oversized EPUB snapshot.")
    if not isinstance(expected_sha256, str) or not re.fullmatch(r"[0-9a-f]{64}", expected_sha256):
        raise ArtifactSpineError("Invalid EPUB receipt digest.")
    if sha256(payload).hexdigest() != expected_sha256:
        raise ArtifactSpineError("EPUB snapshot does not match its receipt.")
    expected_entries = _bound_central_directory(payload)
    try:
        with ZipFile(BytesIO(payload)) as archive:
            entries = archive.infolist()
            if len(entries) != expected_entries:
                raise ArtifactSpineError("Too many EPUB archive members.")
            members = {}
            for info in entries:
                _local_path(info.filename[:-1] if info.is_dir() else info.filename)
                if info.filename != info.orig_filename or info.filename in members:
                    raise ArtifactSpineError("Duplicate or unsupported archive member.")
                members[info.filename] = info
            mime = members.get("mimetype")
            if mime is None or mime.file_size != 20 or archive.read(mime) != b"application/epub+zip":
                raise ArtifactSpineError("Not an EPUB archive.")
            container, _ = _read_xml(archive, members, "META-INF/container.xml")
            roots = container.findall(_CONTAINER + "rootfiles/" + _CONTAINER + "rootfile")
            if container.tag != _CONTAINER + "container" or len(roots) != 1:
                raise ArtifactSpineError("EPUB requires one local package root.")
            if roots[0].get("media-type") != "application/oebps-package+xml":
                raise ArtifactSpineError("Unsupported EPUB package root.")
            package = _local_path(roots[0].get("full-path", ""))
            opf, _ = _read_xml(archive, members, package)
            if opf.tag != _OPF + "package":
                raise ArtifactSpineError("Invalid EPUB package structure.")
            yield archive, members, package, opf
    except (BadZipFile, RuntimeError, NotImplementedError, OSError) as exc:
        raise ArtifactSpineError("Unreadable EPUB archive.") from exc


def read_epub_package_metadata(payload: bytes, expected_sha256: str):
    """Read only the verified package XML, without opening any chapter."""
    with _open_epub_package(payload, expected_sha256) as (_, _, _, opf):
        metadata = opf.findall(_OPF + "metadata")
        if len(metadata) != 1:
            raise ArtifactSpineError("EPUB requires one package metadata element.")
        return metadata[0]


def _inspect_epub_spine(payload: bytes, expected_sha256: str, selected: int | None = None, visitor=None):
    """Return ordinal/title pairs bound to exact snapshot; not rendered or certified."""
    selected_body = None
    with _open_epub_package(payload, expected_sha256) as (archive, members, package, opf):
        if visitor is not None:
            metadata = opf.findall(_OPF + "metadata")
            if len(metadata) != 1:
                raise ArtifactSpineError("EPUB requires one package metadata element.")
            visitor(None, metadata[0])
        manifests, spines = opf.findall(_OPF + "manifest"), opf.findall(_OPF + "spine")
        if opf.tag != _OPF + "package" or len(manifests) != 1 or len(spines) != 1:
            raise ArtifactSpineError("Invalid EPUB package structure.")
        base = package.rpartition("/")[0]
        by_id = {}
        for item in manifests[0].findall(_OPF + "item"):
            key = item.get("id")
            href = _local_path(item.get("href", ""))
            member = (base + "/" if base else "") + href
            if not key or key in by_id or member not in members or members[member].is_dir():
                raise ArtifactSpineError("Invalid or ambiguous EPUB manifest item.")
            by_id[key] = (member, item.get("media-type"))
        rows = spines[0].findall(_OPF + "itemref")
        if not 0 < len(rows) <= _SPINE_LIMIT:
            raise ArtifactSpineError("Unsupported EPUB spine length.")
        seen = set()
        chapters = []
        total = 0
        for ordinal, row in enumerate(rows, 1):
            member, media = by_id.get(row.get("idref"), (None, None))
            if media != "application/xhtml+xml" or member in seen:
                raise ArtifactSpineError("Spine must locate unique local XHTML members.")
            seen.add(member)
            total += members[member].file_size
            if total > _SPINE_XML_LIMIT:
                raise ArtifactSpineError("EPUB spine XML exceeds its total size limit.")
            document, _ = _read_xml(archive, members, member, allow_html_doctype=True)
            if document.tag != _XHTML + "html" or document.find(_XHTML + "body") is None:
                raise ArtifactSpineError("Spine member is not XHTML.")
            if visitor is not None:
                visitor(member, document)
            chapters.append({"ordinal": ordinal, "title": _title(document)})
            if ordinal == selected:
                selected_body = document.find(_XHTML + "body")
    if selected is not None and selected_body is None:
        raise ArtifactSpineError("Chapter ordinal is not in this EPUB.")
    return {"schema": "autobookforge.epub-spine-index.v1", "sha256": expected_sha256, "bytes": len(payload),
            "spine": chapters}, selected_body


def inspect_epub_spine(payload: bytes, expected_sha256: str) -> dict:
    return _inspect_epub_spine(payload, expected_sha256)[0]


def select_epub_spine_body(payload: bytes, expected_sha256: str, ordinal: int):
    if type(ordinal) is not int or not 1 <= ordinal <= _SPINE_LIMIT:
        raise ArtifactSpineError("Invalid EPUB chapter ordinal.")
    index, body = _inspect_epub_spine(payload, expected_sha256, ordinal)
    return index["spine"][ordinal - 1]["title"], body


def visit_epub_documents(payload: bytes, expected_sha256: str, visitor) -> None:
    """Visit package metadata (name None), then exact bounded local spine documents."""
    _inspect_epub_spine(payload, expected_sha256, visitor=visitor)
