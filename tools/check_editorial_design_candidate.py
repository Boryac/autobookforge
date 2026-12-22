"""Combine local EPUB comparison, exact asset evidence and an editor veto."""
from __future__ import annotations

import argparse
from collections import Counter
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import re
from xml.etree import ElementTree as ET
from zipfile import BadZipFile, ZipFile

from check_editorial_watermarks import (
    MAIN_CSS, WATERMARK_CLASS, evidence_declarations, exact_watermarks, inspect_header,
    reviewed_watermarks, strip_canonical_watermark, watermark_headers, watermark_members,
)
from check_epub_delivery import assess
from check_editorial_concealment import new_text_concealment
from check_epub_font_inventory import inventory_bytes
from check_epub_asset_inventory import _scan
from autobookforge.core.reviewed_cover import ReviewedCover
from prepare_registered_figure import line
from check_epub_stylesheet_links import inspect_links
from compare_epub_baseline import MAX_ARCHIVE, compare
from editorial_proposal import read_bounded
from prove_epub_chapter_browser import clean_css
from publisher_asset_receipt import EVIDENCE_LIMIT, MANIFEST_LIMIT


MAX_REVIEW = 16 * 1024
VISUAL = {"not_reviewed", "veto", "operator_reviewed_no_veto"}
SHA = re.compile(r"[0-9a-f]{64}\Z")
LEAF = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,79}\Z")


FONT_STYLE_SHEET = "EPUB/style/typography.css"
FONT_EVIDENCE_LIMIT = 64 * 1024
MAX_REVIEW_FONTS = 16
_FONT_FACE = re.compile(
    r'@font-face \{\n  font-family: "([^"\r\n]{1,96})";\n  font-style: (normal|italic|oblique);\n'
    r'  font-weight: ([1-9][0-9]{0,2}|1000);\n  font-display: swap;\n'
    r'  src: ([^\r\n;]{1,256}(?:,\n       [^\r\n;]{1,256})?);\n\}'
)
_FONT_SOURCE = re.compile(r'url\("\.\./fonts/([a-z0-9][a-z0-9_.-]{0,95})"\) format\("(truetype|opentype|woff2)"\)')
_FONT_FORMAT = {
    "truetype": ((".ttf", ".ttc"), "font/ttf"),
    "opentype": ((".otf",), "font/otf"),
    "woff2": ((".woff2",), "font/woff2"),
}


def parse(raw):
    def unique(items):
        result = {}
        for key, value in items:
            if key in result:
                raise ValueError("duplicate review or asset declaration key")
            result[key] = value
        return result

    return json.loads(raw.decode("utf-8"), object_pairs_hook=unique)


def parse_review(raw):
    if len(raw) > MAX_REVIEW:
        raise ValueError("review exceeds the local size limit")
    result = parse(raw)
    required = {"baseline_sha256", "candidate_sha256", "visual_verdict", "inline_assets"}
    if (not isinstance(result, dict)
            or not required <= result.keys() <= required | {"cover_review", "font_assets", "watermark_assets"}
            or any(not isinstance(result[key], str) or not SHA.fullmatch(result[key])
                   for key in ("baseline_sha256", "candidate_sha256"))
            or not isinstance(result["visual_verdict"], str) or result["visual_verdict"] not in VISUAL
            or not isinstance(result["inline_assets"], list) or len(result["inline_assets"]) > 8):
        raise ValueError("invalid author review dossier")
    declarations = set()
    for item in result["inline_assets"]:
        if (not isinstance(item, dict) or item.keys() != {"declaration", "evidence"}
                or any(not isinstance(v, str) or not LEAF.fullmatch(v) for v in item.values())
                or not item["declaration"].lower().endswith(".json")
                or item["declaration"].lower() in declarations):
            raise ValueError("asset evidence needs distinct declaration and adjacent local evidence filenames")
        declarations.add(item["declaration"].lower())
    if "cover_review" in result:
        cover = result["cover_review"]
        if (not isinstance(cover, dict) or set(cover) != {"brief", "decision", "receipt", "intended_use"}
                or not line(cover["intended_use"], 512)
                or any(not isinstance(cover[key], str) or not LEAF.fullmatch(cover[key])
                       or not cover[key].lower().endswith(".json") for key in ("brief", "decision", "receipt"))
                or len({cover[key].casefold() for key in ("brief", "decision", "receipt")}) != 3):
            raise ValueError("invalid exact cover review declaration")
    font_assets = result.get("font_assets", [])
    if not isinstance(font_assets, list) or len(font_assets) > MAX_REVIEW_FONTS:
        raise ValueError("invalid exact font evidence list")
    seen_font_pins = set()
    for row in font_assets:
        if (not isinstance(row, dict) or row.keys() != {"font_sha256", "evidence", "evidence_sha256"}
                or any(not isinstance(row[k], str) or not SHA.fullmatch(row[k]) for k in ("font_sha256", "evidence_sha256"))
                or not isinstance(row["evidence"], str) or not LEAF.fullmatch(row["evidence"])
                or row["font_sha256"] in seen_font_pins):
            raise ValueError("font evidence requires unique exact font and evidence pins")
        seen_font_pins.add(row["font_sha256"])
    evidence_declarations(result.get("watermark_assets", []))
    return result


def checked_font_rows(artifact):
    check = inventory_bytes(artifact)
    rows = check["fonts"]
    if (check["status"] != "CHECKED" or check["advisories"] or len(rows) > MAX_REVIEW_FONTS
            or any(row["css_sources"] != [FONT_STYLE_SHEET] for row in rows)):
        raise ValueError("font declarations, byte formats or references are outside the exact review scope")
    return {row["member"]: row for row in rows}


def reviewed_font_evidence(rows, evidence, load):
    expected = {row["sha256"] for row in rows.values()}
    if {row["font_sha256"] for row in evidence} != expected:
        raise ValueError("every exact font digest requires one author evidence record")
    for row in evidence:
        raw = load(row["evidence"], FONT_EVIDENCE_LIMIT)
        if not 0 < len(raw) <= FONT_EVIDENCE_LIMIT or sha256(raw).hexdigest() != row["evidence_sha256"]:
            raise ValueError("stale or unreadable exact font evidence")
    return sorted(evidence, key=lambda row: row["font_sha256"])


def canonical_font_prefix(text, font_rows):
    offset, faces, seen_faces, seen_paths, families = 0, [], set(), set(), set()
    while text.startswith("@font-face", offset):
        block = _FONT_FACE.match(text, offset)
        if block is None:
            raise ValueError("only canonical generated font-face declarations are reviewable")
        family, style, weight, source = block.groups()
        if not family.strip() or any(not (ch.isalnum() or ch in " _.-") for ch in family):
            raise ValueError("unsafe generated font family descriptor")
        families.add(family)
        face = (family.casefold(), style, weight)
        if face in seen_faces:
            raise ValueError("ambiguous duplicate font-face declaration")
        seen_faces.add(face)
        formats = set()
        for entry in source.split(",\n       "):
            selected = _FONT_SOURCE.fullmatch(entry)
            if selected is None:
                raise ValueError("unsupported font URL or format descriptor")
            name, extension_type = selected.groups()
            path = "EPUB/fonts/" + name
            extensions, media = _FONT_FORMAT[extension_type]
            witness = font_rows.get(path)
            if (witness is None or witness["media_type"] != media or not name.endswith(extensions)
                    or path in seen_paths or extension_type in formats):
                raise ValueError("unbound or ambiguous exact font source")
            formats.add(extension_type)
            seen_paths.add(path)
        faces.append(block[0])
        offset = block.end()
        while offset < len(text) and text[offset] == "\n":
            offset += 1
    if seen_paths != font_rows.keys():
        raise ValueError("font inventory is not fully represented by canonical generated rules")
    remaining = text[offset:]
    without_comments = re.sub(r"/\*.*?\*/", "", remaining, flags=re.S)
    assignments = tuple(re.findall(r"(?m)^  (font-family|--abf-font-[a-z]+): ([^;\r\n]+);$", without_comments))
    used = {stack.partition(",")[0].strip().strip(chr(34)).strip(chr(39))
            for key, stack in assignments if key == "font-family"}
    if not families <= used:
        raise ValueError("one or more declared font families lack a generated use")
    return (tuple(faces), assignments), remaining


def require_no_unreviewed_css_resources(candidate, font_rows=None, watermarks=None):
    faces = ()
    expected_headers = watermark_headers(watermarks or {})
    actual_headers = {}
    verified_watermark_css = False

    def scan_css(text):
        if WATERMARK_CLASS in text or "abf-watermark-credit" in text:
            raise ValueError("watermark CSS outside the authorized canonical template")
        clean_css(text)
    styles = inspect_links(BytesIO(candidate))
    if not styles["ok"] or styles["skipped"]:
        raise ValueError("stylesheet references outside the local review scope")
    with ZipFile(BytesIO(candidate)) as archive:
        remaining = 8 * 1024 * 1024
        for member in archive.infolist():
            suffix = Path(member.filename).suffix.lower()
            if suffix not in (".css", ".xhtml", ".html"):
                continue
            limit = min(remaining, 1024 * 1024)
            if member.file_size > limit:
                raise ValueError("stylesheet assessment over budget")
            with archive.open(member) as stream:
                raw = stream.read(limit + 1)
            if len(raw) > limit:
                raise ValueError("stylesheet assessment over budget")
            remaining -= len(raw)
            text = raw.decode("utf-8-sig")
            if suffix == ".css":
                if font_rows and member.filename == FONT_STYLE_SHEET:
                    faces, text = canonical_font_prefix(text, font_rows)
                if watermarks and member.filename == MAIN_CSS:
                    text = strip_canonical_watermark(text, len(watermarks))
                    verified_watermark_css = True
                scan_css(text)
                continue
            guarded = text.replace("<!DOCTYPE html>", "", 1)
            if any(marker in guarded for marker in ("\x00", "<!DOCTYPE", "<!ENTITY")):
                raise ValueError("unsupported XHTML metadata for style assessment")
            root = ET.fromstring(guarded)
            if member.filename in expected_headers or WATERMARK_CLASS in guarded or "abf-watermark-credit" in guarded:
                header = inspect_header(root, expected_headers.get(member.filename))
                if header is not None:
                    actual_headers[member.filename] = header
            for node in root.iter():
                if node.get("style"):
                    scan_css(node.get("style"))
                if node.tag == "{http://www.w3.org/1999/xhtml}style":
                    scan_css(node.text or "")
    if font_rows and not faces:
        raise ValueError("canonical generated font stylesheet missing")
    if watermarks and (not verified_watermark_css or actual_headers.keys() != expected_headers.keys()):
        raise ValueError("canonical generated watermark stylesheet or chapter header missing")
    return faces, actual_headers


def checked_metadata(payload, digest):
    """Pin package metadata while allowing the generated modified timestamp to change."""
    from autobookforge.api.artifact_spine import visit_epub_documents

    dc = "{http://purl.org/dc/elements/1.1/}"
    opf = "{http://www.idpf.org/2007/opf}"
    snapshots = []

    def canonical(node, depth=0):
        if depth > 12 or len(node) > 256:
            raise ValueError("metadata outside review scope")
        value = node.text or ""
        tail = node.tail or ""
        return (node.tag, tuple(sorted(node.attrib.items())), value if value.strip() else "",
                tuple(canonical(ch, depth+1) for ch in node), tail if tail.strip() else "")

    def visit(member, metadata):
        if member is not None:
            return
        if len(metadata) > 256 or len(list(metadata.iter())) > 1024:
            raise ValueError("metadata outside review budget")
        stable, stamps = [], 0
        for node in metadata:
            if node.tag == opf+"meta" and node.get("property") == "dcterms:modified":
                stamps += 1
                if (stamps > 1 or set(node.attrib) != {"property"} or len(node)
                        or not re.fullmatch(r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z",node.text or "")):
                    raise ValueError("unsupported generated modification timestamp")
                stable.append(("generated-modified",))
            else:
                stable.append(canonical(node))
        titles = metadata.findall(dc+"title")
        authors = metadata.findall(dc+"creator")
        book = ({"title":titles[0].text, "author":authors[0].text}
                if len(titles)==len(authors)==1 and not len(titles[0]) and not len(authors[0])
                and line(titles[0].text,128) and line(authors[0].text,128) else None)
        snapshots.append((tuple(sorted(metadata.attrib.items())), tuple(stable), book))

    visit_epub_documents(payload,digest,visit)
    if len(snapshots)!=1:
        raise ValueError("expected one package metadata record")
    return snapshots[0]

def evaluate(baseline, candidate, dossier_raw, load, load_cover=None):
    verdict = compare(baseline, candidate)
    out = {
        "state": "hold",
        "baseline_sha256": verdict["baseline_sha256"],
        "candidate_sha256": verdict["candidate_sha256"],
        "dossier_sha256": sha256(dossier_raw).hexdigest(),
        "publication_approved": False,
        "scope": "exact-spine-and-inline-images-plus-operator-declared-visual-review",
        "reasons": [],
        "asset_evidence": [],
    }

    def hold(reason):
        out["reasons"].append(reason)
        return out

    try:
        dossier = parse_review(dossier_raw)
        if any(dossier[key] != out[key] for key in ("baseline_sha256", "candidate_sha256")):
            return hold("review dossier is not bound to these exact EPUB bytes")
        out["operator_visual_verdict"] = dossier["visual_verdict"]
        if dossier["visual_verdict"] == "veto":
            return hold("operator veto; keep deterministic baseline")
        if verdict["state"] != "matched_scope":
            return hold("exact scoped baseline comparison did not match")
        scan_findings = set()
        images = list(_scan(candidate, scan_findings, with_usage=True))
        try:
            candidate_watermarks = exact_watermarks(candidate, images)
            baseline_watermarks = {}
            if candidate_watermarks or watermark_members(baseline):
                baseline_findings = set()
                baseline_images = list(_scan(baseline, baseline_findings, with_usage=True))
                if baseline_findings:
                    return hold("baseline watermark resources are outside the exact local review scope")
                baseline_watermarks = exact_watermarks(baseline, baseline_images)
            if baseline_watermarks != candidate_watermarks:
                return hold("generated watermark bytes, declaration or chapter placement changed from the baseline")
            watermark_facts = reviewed_watermarks(
                candidate, candidate_watermarks, evidence_declarations(dossier.get("watermark_assets", [])), load,
            )
        except (OSError, ValueError, BadZipFile, RuntimeError, ET.ParseError, RecursionError):
            return hold("exact generated watermark placement or author evidence did not verify")
        try:
            baseline_fonts, candidate_fonts = checked_font_rows(baseline), checked_font_rows(candidate)
            if baseline_fonts != candidate_fonts:
                return hold("embedded font declarations, references or exact bytes changed from the baseline")
            facts = reviewed_font_evidence(candidate_fonts, dossier.get("font_assets", []), load)
            candidate_witness = require_no_unreviewed_css_resources(candidate, candidate_fonts, candidate_watermarks)
            if candidate_fonts or candidate_watermarks:
                baseline_witness = require_no_unreviewed_css_resources(baseline, baseline_fonts, baseline_watermarks)
                if baseline_witness != candidate_witness:
                    return hold("canonical font-face or chapter watermark witnesses changed from the baseline")
            if candidate_fonts:
                out["font_evidence"] = {
                    "font_count": len(candidate_fonts), "evidence": facts,
                    "license_verified": False, "glyph_coverage_verified": False,
                }
            if candidate_watermarks:
                out["watermark_evidence"] = watermark_facts
        except (OSError, ValueError, BadZipFile, RuntimeError, ET.ParseError, RecursionError):
            return hold("exact font, generated watermark or local CSS resource safety did not verify")
        if new_text_concealment(baseline, candidate):
            return hold("candidate introduces literal CSS concealment of authored spine text")
        baseline_meta = checked_metadata(baseline, verdict["baseline_sha256"])
        current_meta = checked_metadata(candidate, verdict["candidate_sha256"])
        if baseline_meta != current_meta:
            return hold("exact stable package metadata changed from the deterministic baseline")
        out["stable_package_metadata_matched"] = True

        expected = Counter(digest for chapter in verdict["images"]["candidate_spine"] for _, digest in chapter)
        images = [(row, cover) for row, cover in images if row["member"] not in candidate_watermarks]
        if scan_findings or any(row.get("finding") or not {"cover-xhtml", "spine-xhtml"}.intersection(row["references"])
                                for row, _ in images):
            return hold("unbound or unsupported image resources outside witnessed spine placements")
        covers = [row for row, is_cover in images if is_cover]
        if len(covers) > 1 or any("cover-xhtml" in row["references"] and not is_cover for row, is_cover in images):
            return hold("ambiguous cover declaration or cover reused outside its dedicated page")
        cover_review = dossier.get("cover_review")
        if bool(covers) != (cover_review is not None):
            return hold("one exact human cover review is required for the declared cover, and only that cover")
        if covers:
            if load_cover is None:
                return hold("cover review evidence cannot be rechecked")
            if current_meta[2] is None:
                return hold("cover requires unambiguous title and creator metadata")
            cover, receipt_sha = load_cover(cover_review, current_meta[2])
            row = covers[0]
            cover_pin = row["sha256"]
            if (type(cover) is not ReviewedCover or row["media_type"] != "image/png" or cover.sha256 != cover_pin
                    or verdict["images"]["candidate_spine"][0] != [("image/png", cover_pin)]
                    or not isinstance(receipt_sha, str) or not SHA.fullmatch(receipt_sha)):
                return hold("the actual dedicated cover does not match the accepted candidate")
            expected[cover_pin] -= 1
            if expected[cover_pin] == 0:
                del expected[cover_pin]
            out["cover_evidence"] = {"cover_sha256": cover_pin, "review_receipt_sha256": receipt_sha}
        if sum(expected.values()) > 8:
            return hold("image evidence scope exceeds eight explicitly witnessed placements")
        stacked = {chapter: witness for chapter, witness in candidate_witness[1].items() if witness["opener"] is not None}
        watermark_by_chapter = {
            f"EPUB/chap_{item['chapter_index']:04d}.xhtml": item for item in watermark_facts
        }
        verified_stacks = {}
        found, placements = Counter(), set()
        for entry in dossier["inline_assets"]:
            raw_decl = load(entry["declaration"], MANIFEST_LIMIT)
            evidence = load(entry["evidence"], EVIDENCE_LIMIT)
            outcome = assess(candidate, raw_decl, evidence)
            if not outcome.get("ok") or "receipt" not in outcome:
                return hold("candidate asset evidence or authored placement did not verify")
            declaration = parse(raw_decl)
            chapter = declaration["chapter"]
            if chapter in stacked and declaration.get("placement") == "chapter_opener":
                witness = stacked[chapter]
                decoration = watermark_by_chapter[chapter]
                image = witness["opener"]
                if (chapter in verified_stacks or declaration["chapter_title"] != witness["title"]
                        or any(declaration[key] != image[key] for key in ("asset", "alt", "credit"))
                        or declaration["derivative_sha256"] == decoration["sha256"]
                        or entry["evidence"].casefold() == decoration["evidence"].casefold()
                        or declaration["evidence_sha256"] == decoration["evidence_sha256"]
                        or outcome.get("raster", {}).get("media_type") != "image/png"):
                    return hold("stacked chapter opener and watermark need distinct, separately evidenced PNGs")
                prior = assess(baseline, raw_decl, evidence)
                if (not prior.get("ok") or "receipt" not in prior
                        or prior.get("raster", {}).get("media_type") != "image/png"):
                    return hold("stacked chapter opener evidence did not verify against the exact baseline")
                verified_stacks[chapter] = {
                    "chapter": chapter, "watermark_sha256": decoration["sha256"],
                    "opener_sha256": declaration["derivative_sha256"],
                    "opener_baseline_evidence": prior["receipt"], "opener_candidate_evidence": outcome["receipt"],
                }
            key = (declaration["chapter"], declaration.get("after_paragraph"), declaration.get("chapter_title"))
            if key in placements:
                return hold("duplicate authored asset placement evidence")
            placements.add(key)
            found[declaration["derivative_sha256"]] += 1
            out["asset_evidence"].append(outcome["receipt"])
        if found != expected:
            return hold("complete exact evidence is required for every referenced inline image placement")
        if verified_stacks.keys() != stacked.keys():
            return hold("each canonical stacked header needs one independently verified opener")
        if verified_stacks:
            out["stacked_art_evidence"] = [verified_stacks[key] for key in sorted(verified_stacks)]
        if dossier["visual_verdict"] != "operator_reviewed_no_veto":
            return hold("independent manual visual review not declared")
    except (OSError, ValueError, BadZipFile, RuntimeError, ET.ParseError, RecursionError):
        return hold("invalid dossier, unreachable evidence or unsupported artifact scope")
    out["state"] = "eligible_for_editor_review"
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("dossier", type=Path, help="operator review dossier, not model output")
    args = parser.parse_args()
    try:
        dossier = read_bounded(args.dossier, MAX_REVIEW)
        def cover_loader(declaration, expected_book):
            from export_reviewed_cover import load_accepted_cover
            return load_accepted_cover(args.dossier.parent / declaration["brief"], declaration["decision"],
                                       declaration["receipt"], declaration["intended_use"], expected_book=expected_book)

        result = evaluate(
            read_bounded(args.baseline, MAX_ARCHIVE), read_bounded(args.candidate, MAX_ARCHIVE), dossier,
            lambda leaf, limit: read_bounded(args.dossier.parent / leaf, limit), cover_loader,
        )
    except (OSError, ValueError):
        result = {"state": "hold", "publication_approved": False,
                  "reasons": ["local input unreadable or oversized"]}
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return 0 if result["state"] == "eligible_for_editor_review" else 1


if __name__ == "__main__":
    raise SystemExit(main())
