"""Inventory actual EPUB image bytes against explicit local asset records; no rights approval."""
import argparse
from collections import Counter, defaultdict
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path, PurePosixPath
import re
import stat
from xml.etree import ElementTree as ET
from zipfile import BadZipFile, ZipFile

from catalog_registered_assets import _Budget, _inspect
from chapter_art_markup import stacked_chapter_art
from check_editorial_watermarks import (
    MAIN_CSS, WATERMARK_CLASS, canonical_watermark_css, inspect_header, strip_canonical_watermark,
)
from check_epub_stylesheet_links import HTML, OCF, OPF, local_path
from check_publisher_asset import bounded_read
from prepare_registered_figure import DIGEST, line, load_registry, read_regular
from publisher_asset_receipt import EPUB_LIMIT

SVG = "{http://www.w3.org/2000/svg}"
XLINK = "{http://www.w3.org/1999/xlink}"
CSS_URL = re.compile(r'''url\(\s*(?:"([^"\n]+)"|'([^'\n]+)'|([^\s"'()]+))\s*\)''', re.I)
FONT_TYPES = {"application/vnd.ms-opentype", "application/font-sfnt", "application/font-woff", "application/x-font-ttf"}
IMAGE_LIMIT = 8 * 1024 * 1024


_CHAPTER_NAME = re.compile(r"chap_([0-9]{4,8})\.xhtml")
_MAX_USES = 4096


def _classes(node):
    return node.get("class", "").split()


def _chapter_opener_images(root):
    wrappers = root.findall(f"{HTML}body/{HTML}div")
    stack = stacked_chapter_art(wrappers[0]) if len(wrappers) == 1 else None
    if stack is not None:
        yield stack.image
    for parent in root.iter(HTML + "div"):
        children = list(parent)
        for before, figure, after in zip(children, children[1:], children[2:]):
            if (before.tag in {HTML + "h1", HTML + "h2"}
                    and figure.tag == HTML + "figure" and "abf-chapter-figure" in _classes(figure)
                    and after.tag == HTML + "div" and "chapter-body" in _classes(after)):
                yield from figure.iter(HTML + "img")


def _watermark_marker(root):
    wrappers = root.findall(f"{HTML}body/{HTML}div")
    if len(wrappers) != 1 or not len(wrappers[0]):
        return None
    classes = _classes(wrappers[0][0])
    if classes == [WATERMARK_CLASS]:
        ordinal = None
    elif len(classes) == 2 and classes[0] == WATERMARK_CLASS and re.fullmatch(
        rf"{WATERMARK_CLASS}-00[1-4]", classes[1],
    ):
        ordinal = classes[1].rsplit("-", 1)[1]
    else:
        return None
    try:
        inspect_header(root, classes)
    except ValueError:
        return None
    return (ordinal,)


def _canonical_watermark_urls(text):
    counts = [n for n in range(1, 5) if canonical_watermark_css(n) in text]
    if len(counts) != 1:
        return ()
    count = counts[0]
    try:
        remainder = strip_canonical_watermark(text, count)
    except ValueError:
        return ()
    if WATERMARK_CLASS in remainder or "abf-watermark-credit" in remainder:
        return ()
    if count == 1:
        return ((None, "../images/chapter-watermark-001.png"),)
    return tuple((f"{i:03d}", f"../images/chapter-watermark-{i:03d}.png") for i in range(1, count + 1))


def _scan(snapshot, findings, *, with_usage=False):
    with ZipFile(BytesIO(snapshot)) as archive:
        names = archive.namelist()
        if len(names) > 4096 or len(set(names)) != len(names):
            raise ValueError("archive members exceed scope or are ambiguous")
        known = set(names)
        remaining = 32 * 1024 * 1024

        def read(member, limit):
            nonlocal remaining
            allowance = min(limit, remaining)
            if member not in known or archive.getinfo(member).file_size > allowance:
                raise ValueError("missing or oversized member")
            with archive.open(member) as stream:
                data = bounded_read(stream, allowance)
            remaining -= len(data)
            return data

        def xml(path, limit=4 * 1024 * 1024):
            data = read(path, limit)
            if b"<!ENTITY" in data.replace(b"\x00", b""):
                raise ValueError("unsupported XML entities")
            return ET.fromstring(data)

        container = xml("META-INF/container.xml", 64 * 1024)
        roots = container.findall(f"{OCF}rootfiles/{OCF}rootfile")
        package_path = local_path("", roots[0].get("full-path", "")) if len(roots) == 1 else None
        if package_path is None:
            raise ValueError("expected one local package")
        package = xml(package_path)
        items, by_id, covers = {}, {}, []
        for item in package.findall(f"{OPF}manifest/{OPF}item"):
            path = local_path(package_path, item.get("href", ""))
            key, media = item.get("id"), item.get("media-type", "")
            if path is None or not key or path in items or key in by_id:
                raise ValueError("unresolved or duplicate manifest declaration")
            items[path] = media
            by_id[key] = path
            if "cover-image" in item.get("properties", "").split():
                covers.append(path)
        refs = defaultdict(set)
        for path, media in items.items():
            if media.startswith("image/"):
                refs[path].add("opf-image")
        if len(covers) > 1:
            findings.add("ambiguous-opf-cover-image")

        def track(base, url, kind):
            try:
                path = local_path(base, url)
            except ValueError:
                path = None
            if path is None:
                findings.add("unsupported-image-or-style-reference")
            elif kind == "linked-css" and (items.get(path, "").startswith("font/") or items.get(path) in FONT_TYPES):
                return
            else:
                refs[path].add(kind)
                return path
            return None

        uses = defaultdict(Counter)
        watermark_locations = defaultdict(set)
        use_count = 0
        watermark_candidates = 0

        def use(path, spine_ordinal, chapter_index, kind):
            nonlocal use_count
            if with_usage and path is not None:
                use_count += 1
                if use_count > _MAX_USES:
                    raise ValueError("image usages exceed inventory scope")
                uses[path][(spine_ordinal, chapter_index, kind)] += 1

        sheets = set()
        spine = package.findall(f"{OPF}spine/{OPF}itemref")
        if not spine:
            raise ValueError("expected a local spine")
        for index, entry in enumerate(spine):
            path = by_id.get(entry.get("idref"))
            if items.get(path) != "application/xhtml+xml":
                findings.add("unsupported-spine-document")
                continue
            root = xml(path)
            if root.tag != HTML + "html":
                raise ValueError("invalid spine XHTML")
            if any(key == "{http://www.w3.org/XML/1998/namespace}base" for node in root.iter() for key in node.attrib):
                findings.add("unsupported-xml-base")
            chapter = _CHAPTER_NAME.fullmatch(PurePosixPath(path).name) if with_usage else None
            chapter_index = int(chapter[1]) if chapter and entry.get("linear", "yes") != "no" else None
            openers = set(_chapter_opener_images(root)) if with_usage else set()
            document_sheets = set()
            for node in root.iter():
                if node.tag == HTML + "link" and "stylesheet" in node.get("rel", "").lower().split():
                    sheet = local_path(path, node.get("href", ""))
                    if items.get(sheet) != "text/css":
                        findings.add("unresolved-linked-css")
                    else:
                        sheets.add(sheet)
                        if with_usage:
                            document_sheets.add(sheet)
                if node.tag in {HTML + "img", SVG + "image", HTML + "image"}:
                    cover_page = index == 0 and PurePosixPath(path).name == "cover.xhtml"
                    image = track(path, node.get("src") or node.get("href") or node.get(XLINK + "href") or "",
                                  "cover-xhtml" if cover_page else "spine-xhtml")
                    kind = ("cover" if cover_page and image in covers else "chapter-opener" if node in openers else "inline")
                    use(image, index + 1, chapter_index, kind)
                if ("srcset" in node.attrib or node.tag in {HTML + "base", HTML + "object", HTML + "script",
                        HTML + "iframe", HTML + "source", SVG + "use", HTML + "style"}
                        or re.search(r"url\s*\(|image-set\s*\(", node.get("style", ""), re.I)):
                    findings.add("unsupported-embedded-image-or-style-source")
            if with_usage and chapter_index is not None and MAIN_CSS in document_sheets:
                marker = _watermark_marker(root)
                if marker is not None:
                    watermark_candidates += 1
                    if watermark_candidates > _MAX_USES:
                        raise ValueError("watermark references exceed inventory scope")
                    watermark_locations[marker[0]].add((index + 1, chapter_index))
        for sheet in sorted(sheets):
            raw_css = read(sheet, 1024 * 1024).decode("utf8")
            text = raw_css
            text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
            # Generated chapter ornaments use simple hexadecimal glyph escapes in content strings.
            syntax = re.sub(r'content\s*:\s*"(?:\\[a-fA-F0-9]{1,6})+"', "", text, flags=re.I)
            if re.search(r"@import\b|image-set\s*\(|\\", syntax, re.I):
                findings.add("unsupported-linked-css-syntax")
            for match in CSS_URL.finditer(text):
                track(sheet, next(value for value in match.groups() if value is not None), "linked-css")
            if with_usage and sheet == MAIN_CSS and watermark_locations:
                for ordinal, href in _canonical_watermark_urls(raw_css):
                    target = local_path(sheet, href)
                    if items.get(target) != "image/png":
                        continue
                    for position, chapter_index in sorted(watermark_locations[ordinal]):
                        use(target, position, chapter_index, "chapter-background")
            if re.search(r"url\s*\(", CSS_URL.sub("", text), re.I):
                findings.add("unsupported-linked-css-url")
        if len(refs) > 128:
            raise ValueError("image inventory exceeds scope")
        for path, kinds in sorted(refs.items()):
            media = items.get(path)
            row = {"member": path, "references": sorted(kinds), "media_type": media, "sha256": None}
            if not media or not media.startswith("image/"):
                row["finding"] = "missing-opf-image-declaration"
            else:
                try:
                    row["sha256"] = sha256(read(path, IMAGE_LIMIT)).hexdigest()
                except (ValueError, OSError, BadZipFile):
                    row["finding"] = "unreadable-or-oversized-image-member"
            if with_usage:
                row["uses"] = [
                    {"spine_ordinal": position, "chapter_index": chapter, "kind": kind, "count": count}
                    for (position, chapter, kind), count in sorted(uses[path].items())
                ]
            yield row, covers == [path] and kinds <= {"opf-image", "cover-xhtml"} and "cover-xhtml" in kinds


def inventory(epub, registry, *, epub_sha256, scope, cover_sha256=None):
    if not line(scope, 512) or not isinstance(epub_sha256, str) or not DIGEST.fullmatch(epub_sha256):
        raise ValueError("provide the exact EPUB SHA-256 and human-recorded intended use")
    if cover_sha256 is not None and (not isinstance(cover_sha256, str) or not DIGEST.fullmatch(cover_sha256)):
        raise ValueError("separate cover pin must be exact lowercase SHA-256")
    epub = Path(epub)
    if str(epub).startswith(("\\\\", "//")) or epub.suffix.lower() != ".epub":
        raise ValueError("choose an explicit local EPUB")
    if any(parent.is_symlink() or (getattr(parent.lstat(), "st_file_attributes", 0) &
                                   stat.FILE_ATTRIBUTE_REPARSE_POINT) for parent in epub.absolute().parents):
        raise ValueError("EPUB folder must not use a symbolic link or reparse point")
    snapshot = read_regular(epub, EPUB_LIMIT)
    actual = sha256(snapshot).hexdigest()
    if actual != epub_sha256:
        raise ValueError("EPUB does not match its artifact SHA-256")
    folder, assets = load_registry(registry)
    pins = defaultdict(list)
    for key, entry in assets.items():
        value = entry.get("png_sha256") if isinstance(entry, dict) else None
        if isinstance(value, str) and DIGEST.fullmatch(value):
            pins[value].append((key, entry))

    findings, reports, checked = set(), [], {}
    budget = _Budget()
    cover_seen = False
    try:
        for row, cover_candidate in _scan(snapshot, findings, with_usage=True):
            digest = row["sha256"]
            row["status"] = "HOLD"
            if cover_candidate and cover_sha256 is not None and digest == cover_sha256:
                row["status"] = "SEPARATE-COVER-PIN"
                cover_seen = True
            elif "finding" not in row:
                matches = pins[digest]
                if len(matches) != 1:
                    row["finding"] = "ambiguous-registry-pin" if matches else "unregistered-image"
                elif row["media_type"] != "image/png":
                    row["finding"] = "registered-image-is-not-declared-png"
                else:
                    key, entry = matches[0]
                    if key not in checked:
                        checked[key] = _inspect(key, entry, folder, budget, scope)
                    proof = checked[key]
                    row.update(asset_id=key, evidence_sha256=proof.get("evidence_sha256"), credit=proof["credit"],
                               recorded_scope=proof["human_use_scope"])
                    if proof["eligible_for_manifest"]:
                        row["status"] = "CHECKED"
                    else:
                        row["finding"] = "invalid-registry-evidence" if proof["findings"] else "recorded-scope-mismatch"
                        row["registry_findings"] = proof["findings"]
            reports.append(row)
    except (ValueError, OSError, RuntimeError, BadZipFile, ET.ParseError, NotImplementedError):
        findings.add("archive-outside-inventory-scope-or-unreadable")
    if cover_sha256 is not None and not cover_seen:
        findings.add("separately-pinned-cover-missing-or-used-outside-cover-page")
    ok = not findings and all(row["status"] != "HOLD" for row in reports)
    by_digest = defaultdict(dict)
    for row in reports:
        if row["sha256"] is None:
            continue
        for use in row["uses"]:
            if use["chapter_index"] is not None and use["kind"] != "cover":
                positions = by_digest[row["sha256"]]
                chapter, position = use["chapter_index"], use["spine_ordinal"]
                positions[chapter] = min(positions.get(chapter, position), position)
    advisory = [{"code": "reused-image-across-chapters", "sha256": digest,
                 "spine_ordinals": sorted(positions.values())}
                for digest, positions in sorted(by_digest.items()) if len(positions) > 1]
    return {"schema": "autobookforge.epub-asset-inventory.v1", "epub_sha256": actual,
            "scope": scope, "status": "CHECKED" if ok else "HOLD", "images": reports,
            "findings": sorted(findings), "advisories": advisory, "publication_approved": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("epub")
    parser.add_argument("registry")
    parser.add_argument("--epub-sha256", required=True)
    parser.add_argument("--use", dest="scope", required=True)
    parser.add_argument("--cover-sha256")
    try:
        report = inventory(**vars(parser.parse_args()))
        print(json.dumps(report))
    except (ValueError, OSError, RecursionError) as exc:
        parser.error(str(exc))
    return 0 if report["status"] == "CHECKED" else 1


if __name__ == "__main__":
    raise SystemExit(main())
