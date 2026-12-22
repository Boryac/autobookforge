"""Inventory declared EPUB font bytes and local @font-face URLs, not glyphs or licenses."""
import argparse
from collections import defaultdict
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import posixpath
import re
import stat
from xml.etree import ElementTree as ET
from zipfile import BadZipFile, ZipFile

from check_epub_stylesheet_links import HTML, OCF, OPF, local_path
from check_publisher_asset import bounded_read
from prepare_registered_figure import DIGEST, read_regular
from publisher_asset_receipt import EPUB_LIMIT

MAX_FONT_BYTES = 16 * 1024 * 1024
MAX_MEMBER_BYTES = 8 * 1024 * 1024
MAX_XML_BYTES = 12 * 1024 * 1024
MAX_RECORDS = 128
MAX_PINNED_NOTICES = 16
MAX_PINNED_NOTICE_BYTES = 64 * 1024
_PINNED_NOTICE = re.compile(r"OFL-([0-9a-f]{64})\.txt\Z")
_TTF = (b"\x00\x01\x00\x00", b"ttcf", b"true")
_OTF = (b"OTTO", b"ttcf")
FONT_MEDIA = {
    "font/ttf": _TTF, "font/otf": _OTF, "font/collection": (b"ttcf",),
    "font/woff": (b"wOFF",), "font/woff2": (b"wOF2",),
    "application/font-sfnt": _TTF + _OTF, "application/vnd.ms-opentype": _TTF + _OTF,
    "application/x-font-ttf": _TTF, "application/font-woff": (b"wOFF",),
}
_COMMENTS = re.compile(r"/\*.*?\*/", re.S)
_LITERALS = re.compile(r'''"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*' ''', re.X | re.S)
_FACE = re.compile(r"@font-face\s*\{([^{}]*)}", re.I)
_SRC = re.compile(r"(?:^|;)\s*src\s*:\s*([^;]+)", re.I)
_URL = re.compile(r'''\s*url\(\s*(?:"([a-z0-9_./-]+)"|'([a-z0-9_./-]+)'|([a-z0-9_./-]+))\s*\)
                      (?:\s*format\(\s*["']?[a-z0-9-]+["']?\s*\))?\s*''', re.X | re.I)


def _css(source, sheet, root_path, refs, findings):
    text = _COMMENTS.sub(lambda m: " " * len(m[0]), source)
    skeleton = _LITERALS.sub(lambda m: "x" * len(m[0]), text)
    if re.search(r"@import\b", skeleton, re.I) or any(c in skeleton for c in ("\\", "\x00", "'", '"')):
        findings.add("unsupported-css-font-syntax-or-import")
    matches = list(_FACE.finditer(skeleton))
    if len(matches) != len(re.findall(r"@font-face\b", skeleton, re.I)):
        findings.add("unsupported-font-face-rule")
    for face in matches:
        sources = list(_SRC.finditer(face[1]))
        if len(sources) != 1:
            findings.add("missing-or-ambiguous-font-src")
            continue
        start, end = sources[0].span(1)
        for item in text[face.start(1) + start:face.start(1) + end].split(","):
            match = _URL.fullmatch(item)
            path = (local_path(root_path, next(group for group in match.groups() if group is not None))
                    if match is not None else None)
            if path is None:
                findings.add("unsupported-or-nonlocal-font-source")
            else:
                refs[path].add(sheet)
                if len(refs) > MAX_RECORDS:
                    raise ValueError("font reference budget")



def _pinned_notices(archive, members, by_path, font_dir, report):
    claimed = {path for path in members | by_path.keys()
               if path.startswith(font_dir) and path[len(font_dir):].lower().startswith("ofl-")}
    if len(claimed) > MAX_PINNED_NOTICES:
        raise ValueError("pinned notice member budget")
    for path in sorted(claimed):
        row = {"member": path, "sha256": None, "bytes": None, "status": "HOLD"}
        report["notices"].append(row)
        match = _PINNED_NOTICE.fullmatch(path[len(font_dir):])
        if not match:
            row["finding"] = "pinned-notice-member-name-invalid"
        elif by_path.get(path) != "text/plain":
            row["finding"] = "pinned-notice-opf-declaration-missing-or-wrong"
        elif path not in members:
            row["finding"] = "pinned-notice-member-missing"
        else:
            info = archive.getinfo(path)
            row["bytes"] = info.file_size
            if (not 1 <= info.file_size <= MAX_PINNED_NOTICE_BYTES
                    or stat.S_IFMT(info.external_attr >> 16) not in (0, stat.S_IFREG)):
                row["finding"] = "pinned-notice-size-or-type-outside-scope"
                continue
            with archive.open(info) as stream:
                blob = bounded_read(stream, info.file_size)
            row["sha256"] = sha256(blob).hexdigest()
            if len(blob) != info.file_size or row["sha256"] != match[1]:
                row["finding"] = "pinned-notice-digest-mismatch"
            else:
                row["status"] = "CHECKED"
    return claimed


def _scan(snapshot, max_font_bytes, report):
    flags = set()
    report["findings"] = flags
    with ZipFile(BytesIO(snapshot)) as archive:
        names = archive.namelist()
        if len(names) > 4096 or len(names) != len(set(names)):
            raise ValueError("ambiguous or oversized ZIP directory")
        members = set(names)
        remaining = MAX_XML_BYTES

        def data(path, cap):
            nonlocal remaining
            limit = min(cap, remaining)
            if path not in members or archive.getinfo(path).file_size > limit:
                raise ValueError("missing or over-budget publication resource")
            with archive.open(path) as stream:
                raw = bounded_read(stream, limit)
            remaining -= len(raw)
            return raw.decode("utf-8-sig")

        def xml(path, cap=1024 * 1024):
            raw = data(path, cap).replace("<!DOCTYPE html>", "", 1)
            if any(token in raw for token in ("<!DOCTYPE", "<!ENTITY", "\x00")):
                raise ValueError("unsupported XML")
            root = ET.fromstring(raw)
            if any("{http://www.w3.org/XML/1998/namespace}base" in node.attrib for node in root.iter()):
                raise ValueError("unsupported XML base")
            return root

        roots = xml("META-INF/container.xml", 64 * 1024).findall(f"{OCF}rootfiles/{OCF}rootfile")
        opf = local_path("", roots[0].get("full-path", "")) if len(roots) == 1 else None
        if not opf:
            raise ValueError("requires one local OPF")
        package = xml(opf)
        by_path, by_id = {}, {}
        for node in package.findall(f"{OPF}manifest/{OPF}item"):
            ident = node.get("id")
            path = local_path(opf, node.get("href", ""))
            if not ident or not path or ident in by_id or path in by_path:
                raise ValueError("missing or ambiguous OPF manifest path")
            by_id[ident] = path
            by_path[path] = node.get("media-type", "")
        sheets, documents, refs = set(), set(), defaultdict(set)
        sheet_documents = defaultdict(set)
        spine = package.findall(f"{OPF}spine/{OPF}itemref")
        if not 1 <= len(spine) <= 256:
            raise ValueError("spine outside document budget")
        for node in spine:
            path = by_id.get(node.get("idref"))
            if by_path.get(path) != "application/xhtml+xml":
                raise ValueError("unsupported spine media type")
            if path in documents:
                continue
            documents.add(path)
            page = xml(path)
            if page.tag != HTML + "html" or page.find(f"{HTML}head/{HTML}base") is not None:
                raise ValueError("unsupported spine document base")
            for link in page.findall(f"{HTML}head/{HTML}link"):
                if "stylesheet" in link.get("rel", "").lower().split():
                    sheet = local_path(path, link.get("href", ""))
                    if by_path.get(sheet) != "text/css":
                        flags.add("missing-or-unsupported-linked-stylesheet")
                    else:
                        sheets.add(sheet)
                        sheet_documents[sheet].add(path)
            for embedded in page.iter(HTML + "style"):
                _css(embedded.text or "", path, path, refs, flags)
        for sheet in sorted(sheets):
            _css(data(sheet, 512 * 1024), sheet, sheet, refs, flags)
        declared = {path for path, media in by_path.items() if media in FONT_MEDIA or media.startswith("font/")}
        font_dir = posixpath.join(posixpath.dirname(opf), "fonts") + "/"
        claimed = _pinned_notices(archive, members, by_path, font_dir, report)
        declared -= claimed
        notices = {font_dir + name for name in ("OFL.txt", "FONT-LICENSES.txt")} | claimed
        apparent = {name for name in members if not name.endswith("/") and (
            re.search(r"\.(?:otf|ttf|ttc|woff2?|otc)\Z", name, re.I) or name.startswith(font_dir)
        )} - notices
        if apparent - declared:
            report["advisories"].append("unregistered-font-resource")
        paths = declared | refs.keys()
        if len(paths) > MAX_RECORDS:
            raise ValueError("font inventory member budget")
        total = sum(archive.getinfo(path).file_size for path in declared if path in members)
        report["total_declared_font_bytes"] = total
        if total > max_font_bytes:
            flags.add("aggregate-font-budget-exceeded")
        if declared - refs.keys():
            report["advisories"].append("unreferenced-declared-font")
        consumed_font_bytes = 0
        for path in sorted(paths):
            css_sources = sorted(refs.get(path, ()))
            row = {"member": path, "media_type": by_path.get(path), "css_sources": css_sources,
                   "stylesheet_documents": {
                       sheet: sorted(sheet_documents[sheet]) if sheet in sheet_documents else [sheet]
                       for sheet in css_sources
                   },
                   "sha256": None, "bytes": None, "status": "HOLD"}
            report["fonts"].append(row)
            formats = FONT_MEDIA.get(row["media_type"])
            if formats is None:
                row["finding"] = "missing-or-wrong-opf-font-declaration"
            elif path not in members:
                row["finding"] = "font-member-missing"
            else:
                info = archive.getinfo(path)
                row["bytes"] = info.file_size
                if (not 4 <= info.file_size <= MAX_MEMBER_BYTES
                        or stat.S_ISLNK(info.external_attr >> 16)):
                    row["finding"] = "font-member-size-or-type-outside-scope"
                elif consumed_font_bytes + info.file_size > max_font_bytes:
                    row["finding"] = "font-byte-budget-exceeded"
                else:
                    consumed_font_bytes += info.file_size
                    with archive.open(info) as stream:
                        blob = bounded_read(stream, info.file_size)
                    if len(blob) != info.file_size or not blob.startswith(formats):
                        row["finding"] = "font-signature-or-length-mismatch"
                    else:
                        report["total_checked_font_bytes"] += len(blob)
                        row.update(sha256=sha256(blob).hexdigest(), status="CHECKED")


def inventory(epub, *, epub_sha256, max_font_bytes=MAX_FONT_BYTES):
    epub = Path(epub)
    if (str(epub).startswith(("\\\\", "//")) or epub.suffix.lower() != ".epub"
            or not isinstance(epub_sha256, str) or not DIGEST.fullmatch(epub_sha256)
            or type(max_font_bytes) is not int or not 1 <= max_font_bytes <= MAX_FONT_BYTES):
        raise ValueError("provide a local EPUB, exact artifact SHA-256 and bounded font budget")
    if any(parent.is_symlink() or (getattr(parent.lstat(), "st_file_attributes", 0) &
                                   stat.FILE_ATTRIBUTE_REPARSE_POINT) for parent in epub.absolute().parents):
        raise ValueError("EPUB folder must not use a symbolic link or reparse point")
    snapshot = read_regular(epub, EPUB_LIMIT)
    if sha256(snapshot).hexdigest() != epub_sha256:
        raise ValueError("EPUB does not match its artifact SHA-256")
    return inventory_bytes(snapshot, max_font_bytes=max_font_bytes)


def inventory_bytes(snapshot, *, max_font_bytes=MAX_FONT_BYTES):
    """Inspect exact already-loaded EPUB bytes with the same inventory limits."""
    if (not isinstance(snapshot, bytes) or not 0 < len(snapshot) <= EPUB_LIMIT
            or type(max_font_bytes) is not int or not 1 <= max_font_bytes <= MAX_FONT_BYTES):
        raise ValueError("provide bounded EPUB bytes and a bounded font budget")
    epub_sha256 = sha256(snapshot).hexdigest()
    report = {"schema": "autobookforge.epub-font-inventory.v1", "epub_sha256": epub_sha256, "fonts": [], "notices": [],
              "advisories": [], "total_declared_font_bytes": None, "total_checked_font_bytes": 0,
              "max_font_bytes": max_font_bytes, "license_verified": False, "glyph_coverage_verified": False}
    try:
        _scan(snapshot, max_font_bytes, report)
    except (OSError, ValueError, RuntimeError, BadZipFile, NotImplementedError, ET.ParseError):
        report["findings"].add("unreadable-ambiguous-or-unsupported-font-package")
    report["findings"] = sorted(report["findings"])
    report["status"] = ("HOLD" if report["findings"] or any(row["status"] == "HOLD" for row in report["fonts"] + report["notices"])
                        else "CHECKED")
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("epub")
    parser.add_argument("--epub-sha256", required=True)
    parser.add_argument("--max-font-bytes", type=int, default=MAX_FONT_BYTES)
    try:
        report = inventory(**vars(parser.parse_args()))
        print(json.dumps(report))
    except (OSError, ValueError) as exc:
        parser.error(str(exc))
    return 0 if report["status"] == "CHECKED" else 1


if __name__ == "__main__":
    raise SystemExit(main())
