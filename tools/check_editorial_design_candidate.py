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

from check_epub_delivery import assess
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
    if (not isinstance(result, dict)
            or set(result) not in ({"baseline_sha256", "candidate_sha256", "visual_verdict", "inline_assets"},
                                   {"baseline_sha256", "candidate_sha256", "visual_verdict", "inline_assets", "cover_review"})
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
    return result


def require_no_unreviewed_css_resources(candidate):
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
                clean_css(text)
                continue
            guarded = text.replace("<!DOCTYPE html>", "", 1)
            if any(marker in guarded for marker in ("\x00", "<!DOCTYPE", "<!ENTITY")):
                raise ValueError("unsupported XHTML metadata for style assessment")
            root = ET.fromstring(guarded)
            for node in root.iter():
                if node.get("style"):
                    clean_css(node.get("style"))
                if node.tag == "{http://www.w3.org/1999/xhtml}style":
                    clean_css(node.text or "")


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
        require_no_unreviewed_css_resources(candidate)

        expected = Counter(digest for chapter in verdict["images"]["candidate_spine"] for _, digest in chapter)
        scan_findings = set()
        images = list(_scan(candidate, scan_findings))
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
            cover, receipt_sha = load_cover(cover_review)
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
        found, placements = Counter(), set()
        for entry in dossier["inline_assets"]:
            raw_decl = load(entry["declaration"], MANIFEST_LIMIT)
            evidence = load(entry["evidence"], EVIDENCE_LIMIT)
            outcome = assess(candidate, raw_decl, evidence)
            if not outcome.get("ok") or "receipt" not in outcome:
                return hold("candidate asset evidence or authored placement did not verify")
            declaration = parse(raw_decl)
            key = (declaration["chapter"], declaration.get("after_paragraph"), declaration.get("chapter_title"))
            if key in placements:
                return hold("duplicate authored asset placement evidence")
            placements.add(key)
            found[declaration["derivative_sha256"]] += 1
            out["asset_evidence"].append(outcome["receipt"])
        if found != expected:
            return hold("complete exact evidence is required for every referenced inline image placement")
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
        def cover_loader(declaration):
            from export_reviewed_cover import load_accepted_cover
            return load_accepted_cover(args.dossier.parent / declaration["brief"], declaration["decision"],
                                       declaration["receipt"], declaration["intended_use"])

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
