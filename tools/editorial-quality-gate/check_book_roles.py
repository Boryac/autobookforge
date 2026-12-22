"""Read-only EPUB role/relationship evidence; not a substitute for EPUBCheck."""
import argparse
from collections import Counter
import json
from pathlib import Path, PurePosixPath
import re
from urllib.parse import unquote, urlsplit
from xml.etree import ElementTree as ET
from zipfile import BadZipFile, ZipFile

EPUB = "{http://www.idpf.org/2007/ops}type"
XHTML = "{http://www.w3.org/1999/xhtml}"
OPF = "{http://www.idpf.org/2007/opf}"
CONTAINER = "{urn:oasis:names:tc:opendocument:xmlns:container}"
CAPS = (2048, 128 * 1024**2, 16 * 1024**2, 2 * 1024**2)
ROLES = {
    "cover": {"cover"}, "half_title": {"halftitlepage"}, "title": {"titlepage"},
    "chapters": {"chapter"}, "endnotes": {"endnotes", "rearnotes"},
    "credits": {"credits"}, "rear": {"acknowledgments", "afterword", "epilogue"},
}


def member_name(name):
    return (name and len(name) <= 512 and not any(ord(c) < 32 for c in name)
            and not any(c in name for c in "\\:") and not name.startswith("/")
            and all(part not in ("", ".", "..") for part in name.split("/")))


def resolve(origin, href):
    ref = urlsplit(href)
    if ref.scheme or ref.netloc:
        return None
    p = unquote(ref.path, errors="strict")
    if ref.query or p.startswith("/") or "\\" in p or ":" in p or any(ord(c) < 32 for c in p):
        raise ValueError("invalid URL")
    if not p:
        return origin, unquote(ref.fragment, errors="strict")
    parts = list(PurePosixPath(origin).parent.parts)
    for part in p.split("/"):
        if part in ("", "."):
            continue
        if part == "..":
            if not parts:
                raise ValueError("escape")
            parts.pop()
        else:
            parts.append(part)
    name = "/".join(parts)
    if not member_name(name):
        raise ValueError("invalid member")
    return name, unquote(ref.fragment, errors="strict")


def tokens(node):
    return set(node.get(EPUB, "").split())


def hidden(node):
    return ("hidden" in node.attrib or node.get("aria-hidden") == "true"
            or bool(re.search(r"(?i)(display\s*:\s*none|visibility\s*:\s*hidden)", node.get("style", ""))))



def native_rear_role(package, member, body, visible):
    """Recognize only AutoBookForge's two authored rear slots (never generic backmatter)."""
    if "abf-whole-edition" not in body.get("class", "").split():
        return None
    sections = [n for n in body if n.tag == XHTML + "section" and visible(n)]
    if len(sections) != 1:
        return None
    section = sections[0]
    if "abf-whole-rear" not in section.get("class", "").split():
        return None
    for tag in ("h1", "p"):
        if not any(n.tag == XHTML + tag and visible(n) and "".join(n.itertext()).strip()
                   for n in section):
            return None
    if resolve(package, "text/rights.xhtml") == (member, "") and tokens(section) in (
            {"copyright-page"}, {"backmatter", "copyright-page"}):
        return "rights"
    if resolve(package, "text/edition.xhtml") == (member, "") and tokens(section) == {"backmatter", "colophon"}:
        return "colophon"
    return None


def check_note_relationships(documents, issues):
    """Check explicit note links only; an absent backlink is not an error."""
    notes, references, backs = set(), {}, []

    def marker(node, types):
        return bool(tokens(node) & types
                    or set(node.get("role", "").split()) & {"doc-" + value for value in types})

    def destination(member, node):
        try:
            return resolve(member, node.get("href", ""))
        except (ValueError, UnicodeError):
            return None

    for member, doc in documents.items():
        body = doc.find(XHTML + "body")
        if body is None:
            continue
        # Store only anchors and mark relationships, never the authored text.
        parent = {child: node for node in body.iter() for child in node}
        for node in body.iter():
            anchor = node.get("id")
            if anchor and marker(node, {"footnote", "endnote", "rearnote"}):
                notes.add((member, anchor))
            if node.tag != XHTML + "a":
                continue
            if marker(node, {"noteref"}):
                if anchor:
                    references[member, anchor] = destination(member, node)
                else:
                    issues["semantic_noteref_without_id"] += 1
            if marker(node, {"backlink"}):
                ancestor = parent.get(node)
                while ancestor is not None and not (
                        ancestor.get("id") and marker(ancestor, {"footnote", "endnote", "rearnote"})):
                    ancestor = parent.get(ancestor)
                origin = (member, ancestor.get("id")) if ancestor is not None else None
                backs.append((origin, destination(member, node)))

    for target in references.values():
        if target not in notes:
            issues["semantic_noteref_target_not_note"] += 1
    for origin, target in backs:
        if origin is None or target is None or references.get(target) != origin:
            issues["semantic_backlink_mismatch"] += 1


def inspect(path, *, whole=False, require_endnotes=False, require_rear=False, require_credits=False,
            cover_optional=False, strict_notes=False):
    issues, count = Counter(), Counter()
    try:
        result = _inspect(path, issues, count, whole, require_endnotes, require_rear, require_credits, cover_optional, strict_notes)
    except (OSError, ValueError, LookupError, RuntimeError, BadZipFile, ET.ParseError, EOFError):
        issues["unreadable_or_invalid_archive"] += 1
        result = []
    return {"ok": not issues, "scope": "whole-book" if whole else "structure",
            "roles_in_spine": result, "counts": dict(count), "issues": dict(issues)}


def _inspect(path, issues, count, whole, endnotes, rear, credits, cover_optional, strict_notes):
    max_entries, max_sum, max_member, max_xml = CAPS
    if Path(path).stat().st_size > max_sum:
        issues["archive_size_limit"] += 1
        return []
    with ZipFile(path) as z:
        files = [e for e in z.infolist() if not e.is_dir()]
        names = {e.filename for e in files}
        if (len(z.infolist()) > max_entries or sum(e.file_size for e in files) > max_sum
                or any(e.file_size > max_member or e.flag_bits & 1 for e in files)):
            issues["archive_member_limits"] += 1
            return []
        if len(names) != len(files) or not all(map(member_name, names)):
            issues["unsafe_or_duplicate_members"] += 1
            return []
        if "mimetype" not in names or z.getinfo("mimetype").file_size != 20 or z.read("mimetype") != b"application/epub+zip":
            issues["missing_epub_mimetype"] += 1
        documents = {}
        def xml(name):
            if name not in documents:
                entry = z.getinfo(name)
                if entry.file_size > max_xml:
                    raise ValueError("XML cap")
                raw = z.read(entry)  # Full bounded read includes ZIP CRC check.
                # EPUB XML is UTF-8/16; reject all other encodings and entity declarations before parsing.
                encoding = "utf-16" if raw.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig"
                s = raw.decode(encoding)
                # Simple HTML5 doctype has no external or internal entity subset.
                s = re.sub(r"<!DOCTYPE\s+html\s*>", "", s, count=1, flags=re.I)
                if "\x00" in s or re.search(r"<!\s*(?:DOCTYPE|ENTITY)\b", s, re.I):
                    raise ValueError("unsafe XML")
                documents[name] = ET.fromstring(s)
            return documents[name]

        rootfiles = xml("META-INF/container.xml").findall(f"{CONTAINER}rootfiles/{CONTAINER}rootfile")
        if len(rootfiles) != 1 or rootfiles[0].get("media-type") != "application/oebps-package+xml":
            issues["single_epub_rootfile_required"] += 1
            return []
        package = rootfiles[0].get("full-path", "")
        if not member_name(package):
            raise ValueError("unsafe package")
        opf = xml(package)
        if opf.tag != f"{OPF}package" or not opf.get("version", "").startswith("3"):
            issues["epub3_package_required"] += 1
            return []
        manifest = {}
        navs = []
        for item in opf.findall(f"{OPF}manifest/{OPF}item"):
            item_id, media = item.get("id"), item.get("media-type")
            target = resolve(package, item.get("href", ""))
            if not item_id or item_id in manifest or not target or target[1] or target[0] not in names:
                issues["invalid_manifest_entry"] += 1
                continue
            member = target[0]
            manifest[item_id] = (member, media)
            if "nav" in item.get("properties", "").split():
                navs.append((item_id, member))
        if len({m for m, _ in manifest.values()}) != len(manifest):
            issues["duplicate_manifest_target"] += 1
        spine = []
        for item in opf.findall(f"{OPF}spine/{OPF}itemref"):
            key = item.get("idref")
            if key not in manifest or manifest[key][1] != "application/xhtml+xml":
                issues["invalid_spine_item"] += 1
                continue
            spine.append((key, manifest[key][0], item.get("linear") != "no"))
        if not spine or len({m for _, m, _ in spine}) != len(spine):
            issues["empty_or_duplicate_spine"] += 1
        anchors, roles, references = {}, {}, {}
        manifest_media = dict(manifest.values())
        media_checked = set()
        leaves = [m for m, ty in manifest.values() if ty == "application/xhtml+xml"]
        for member in leaves:
            doc = xml(member)
            body = doc.find(f"{XHTML}body")
            if doc.tag != f"{XHTML}html" or body is None:
                issues["invalid_xhtml_document"] += 1
                continue
            parent = {child: n for n in doc.iter() for child in n}
            def visible(node):
                while node is not None:
                    if hidden(node):
                        return False
                    node = parent.get(node)
                return True
            ids = [node.get("id") for node in doc.iter() if node.get("id")]
            if len(set(ids)) != len(ids):
                issues["duplicate_fragment"] += 1
            anchors[member] = set(ids)
            semantic = set().union(*(tokens(n) for n in body.iter() if
                                      n.tag in {XHTML + t for t in ("body", "section", "article", "aside", "div")}
                                      and visible(n)))
            roles[member] = [role for role, options in ROLES.items() if semantic & options]
            role = native_rear_role(package, member, body, visible)
            if role is not None:
                roles[member].append(role)
            refs = []
            for node in body.iter(f"{XHTML}a"):
                if "href" in node.attrib:
                    refs.append((node.get("href"), bool(tokens(node) & {"noteref", "backlink"})))
                elif tokens(node) & {"noteref", "backlink"}:
                    issues["missing_note_href"] += 1
            references[member] = refs
            for figure in body.iter(f"{XHTML}figure"):
                count["figures"] += 1
                captions = list(figure.findall(f"{XHTML}figcaption"))
                if len(captions) != 1 or not "".join(captions[0].itertext()).strip():
                    issues["figure_caption_missing"] += 1
                images = list(figure.iter(f"{XHTML}img"))
                if not images:
                    issues["figure_image_missing"] += 1
            for image in body.iter(f"{XHTML}img"):
                count["images"] += 1
                art = resolve(member, image.get("src", ""))
                if not art or art[1] or not (manifest_media.get(art[0]) or "").startswith("image/"):
                    issues["image_not_local_manifest_resource"] += 1
                elif art[0] not in media_checked:
                    z.read(art[0])  # Bounded above, validate the actual referenced image CRC.
                    media_checked.add(art[0])
                explicit_decorative = image.get("role") in {"presentation", "none"} or image.get("aria-hidden") == "true"
                if image.get("alt") is None or not (image.get("alt", "").strip() or explicit_decorative):
                    issues["image_alt_missing"] += 1

        def link_target(origin, href, is_note=False):
            try:
                target = resolve(origin, href)
            except (ValueError, UnicodeError):
                issues["invalid_link_target"] += 1
                return None
            if not target:
                if is_note:
                    issues["nonlocal_note_target"] += 1
                return None
            destination, fragment = target
            if destination not in names or (fragment and fragment not in anchors.get(destination, set())):
                issues["unresolved_internal_link"] += 1
            if is_note and (not fragment or fragment not in anchors.get(destination, set())):
                issues["unresolved_note_fragment"] += 1
            return destination

        for source, refs in references.items():
            for href, note in refs:
                link_target(source, href, note)

        if strict_notes:
            check_note_relationships({member: xml(member) for member in leaves}, issues)

        toc_members = []
        if len(navs) != 1 or navs[0][1] not in anchors:
            issues["exactly_one_official_navigation_required"] += 1
        else:
            nav_id, member = navs[0]
            doc = xml(member)
            parents = {child: n for n in doc.iter() for child in n}
            def visible_toc(n):
                while n is not None:
                    if hidden(n):
                        return False
                    n = parents.get(n)
                return True
            navs_with_toc = [n for n in doc.iter(f"{XHTML}nav") if "toc" in tokens(n)]
            if len(navs_with_toc) != 1 or not visible_toc(navs_with_toc[0]):
                issues["exactly_one_visible_toc_required"] += 1
            else:
                for a in navs_with_toc[0].iter(f"{XHTML}a"):
                    try:
                        target = resolve(member, a.get("href", ""))
                    except ValueError:
                        target = None
                    if target and visible_toc(a):
                        toc_members.append(target[0])
                if not toc_members:
                    issues["empty_visible_toc"] += 1
            if whole and not any(k == nav_id and linear for k, _, linear in spine):
                issues["navigation_not_in_reading_spine"] += 1

        seq, positions, chapters = [], {}, []
        for _, member, linear in spine:
            entry = list(roles.get(member, ()))
            if navs and member == navs[0][1]:
                entry.insert(0, "navigation")
            if not linear:
                if entry:
                    issues["book_role_not_linear"] += 1
                continue
            if "chapters" in entry:
                chapters.append(member)
            for role in entry:
                count[role] += 1
                positions.setdefault(role, []).append(len(seq))
            seq.append(entry or ["unclassified"])

        if whole:
            required = ["half_title", "title", "navigation", "chapters"]
            if not cover_optional:
                required.insert(0, "cover")
            if endnotes:
                required.append("endnotes")
            if rear:
                required.append("rear")
            if credits:
                required.append("credits")
            for role in required:
                if role not in positions:
                    issues["missing_" + role] += 1
            for role in ("cover", "half_title", "title", "navigation"):
                if len(positions.get(role, ())) > 1:
                    issues["duplicate_" + role] += 1
            front_roles = [positions[k][0] for k in ("cover", "half_title", "title", "navigation") if k in positions]
            if any(a >= b for a, b in zip(front_roles, front_roles[1:])):
                issues["front_matter_order"] += 1
            if chapters:
                first, last = min(positions["chapters"]), max(positions["chapters"])
                if any(p >= first for p in front_roles) or any(p <= last for r in ("endnotes", "rear", "credits", "rights", "colophon") for p in positions.get(r, ())):
                    issues["book_role_order"] += 1
                listed = list(dict.fromkeys(m for m in toc_members if m in chapters))
                if listed != chapters:
                    issues["toc_missing_or_reorders_chapters"] += 1
        return seq


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("epub", type=Path)
    for flag in ("whole-book", "require-endnotes", "require-rear", "require-credits", "cover-optional", "strict-notes"):
        p.add_argument("--" + flag, action="store_true")
    args = p.parse_args()
    if not args.whole_book and (args.require_endnotes or args.require_rear or args.require_credits or args.cover_optional):
        p.error("role requirements need --whole-book")
    report = inspect(args.epub, whole=args.whole_book, require_endnotes=args.require_endnotes,
                     require_rear=args.require_rear, require_credits=args.require_credits,
                     cover_optional=args.cover_optional, strict_notes=args.strict_notes)
    print(json.dumps(report, ensure_ascii=True, indent=2, sort_keys=True))
    return 0 if report["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
