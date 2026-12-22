"""Read-only, receipt-bound geometry check for plain local print PDFs."""
from __future__ import annotations

import argparse
from decimal import Decimal, InvalidOperation
from hashlib import sha256
import json
import math
import os
from pathlib import Path
import re
import stat
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))
from autobookforge.api.artifact_receipt import _identity, _regular_leaf

_LIMIT = 16 * 1024 * 1024
_PAGES = 500
_OVERLAP_PAGE_LIMIT = 16
_PAINT_LOG_LIMIT = 4096
_OVERLAP_PAIR_LIMIT = 8192
_FINDING_LIMIT = 16
_TOLERANCE = Decimal("0.25")  # PDF points
_MM_PER_POINT = Decimal("25.4") / 72
_NUMBER = re.compile(r"[+-]?(?:\d{1,8}(?:\.\d{0,12})?|\.\d{1,12})", re.ASCII)
_INPUT = re.compile(r"\d{1,4}(?:\.\d{1,3})?", re.ASCII)


def _snapshot(path: Path) -> bytes:
    if path.as_posix().startswith("//") or path.suffix.lower() != ".pdf":
        raise ValueError("Choose an ordinary local PDF.")
    named = _regular_leaf(path)
    flags = os.O_RDONLY | getattr(os, "O_BINARY", 0) | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    with os.fdopen(os.open(path, flags), "rb") as stream:
        opened = os.fstat(stream.fileno())
        if not stat.S_ISREG(opened.st_mode) or not 0 < opened.st_size <= _LIMIT or opened.st_size != named.st_size or (
                opened.st_ino and named.st_ino and (opened.st_dev, opened.st_ino) != (named.st_dev, named.st_ino)):
            raise ValueError("Unsupported or changed PDF.")
        data = stream.read(opened.st_size + 1)
        if (len(data) != opened.st_size or _identity(opened) != _identity(os.fstat(stream.fileno()))
                or _identity(named) != _identity(_regular_leaf(path))):
            raise ValueError("PDF changed during inspection.")
    return data


def _points(mm: str, *, positive: bool) -> Decimal:
    if not _INPUT.fullmatch(mm):
        raise ValueError("Expected plain millimetre dimensions (up to three decimal places).")
    number = Decimal(mm)
    if (positive and not number) or number > 2000:
        raise ValueError("Dimensions must be in supported range.")
    return number / _MM_PER_POINT


def _box(doc, xref: int, name: str) -> tuple[str, tuple[Decimal, ...] | None]:
    kind, literal = doc.xref_get_key(xref, name)
    if kind == "null":
        return "missing_explicit_box", None
    if kind != "array" or len(literal) > 128 or not literal.startswith("[") or not literal.endswith("]"):
        return "unsupported_box", None
    tokens = re.split(r"\s+", literal[1:-1].strip())
    if len(tokens) != 4 or not all(_NUMBER.fullmatch(token) for token in tokens):
        return "unsupported_box", None
    result = tuple(map(Decimal, tokens))
    if result[0] >= result[2] or result[1] >= result[3]:
        return "unsupported_box", None
    return "observed", result


def _contains(outer, inner) -> bool:
    return all(out - inside <= _TOLERANCE for out, inside in zip(outer[:2], inner[:2])) and all(
        inside - out <= _TOLERANCE for out, inside in zip(outer[2:], inner[2:]))


def _dimensions(box):
    return [float(round((box[2] - box[0]) * _MM_PER_POINT, 3)),
            float(round((box[3] - box[1]) * _MM_PER_POINT, 3))]


def _page(doc, page, expected):
    xref = page.xref
    width, height, bleed_margin = expected
    unit = doc.xref_get_key(xref, "UserUnit")
    unit_ok = unit[0] == "null" or (
        unit[0] in {"int", "float"} and _NUMBER.fullmatch(unit[1]) and Decimal(unit[1]) == 1)
    if not unit_ok or page.rotation != 0:
        return {"state": "unsupported_coordinate_space", "boxes": {}}
    boxes = dict((name, _box(doc, xref, name)) for name in ("MediaBox", "TrimBox", "BleedBox", "CropBox"))
    output = {"boxes": {name: {"state": state, **({"size_mm": _dimensions(box)} if box else {})}
                        for name, (state, box) in boxes.items()}}
    media, trim, bleed = (boxes[name][1] for name in ("MediaBox", "TrimBox", "BleedBox"))
    crop_state, crop = boxes["CropBox"]
    # With no direct CropBox, effective crop may still be inherited. Only
    # observable directly declared crop can be used to claim full box visibility.
    if not all((media, trim, bleed)) or crop_state != "observed":
        return {**output, "state": "boxes_incomplete_or_unsupported"}
    margins = (trim[0] - bleed[0], trim[1] - bleed[1], bleed[2] - trim[2], bleed[3] - trim[3])
    output["bleed_left_bottom_right_top_mm"] = [float(round(x * _MM_PER_POINT, 3)) for x in margins]
    values = (trim[2] - trim[0], trim[3] - trim[1])
    checks = {"trim_size": all(abs(x-y) <= _TOLERANCE for x,y in zip(values, (width,height))),
              "minimum_bleed": all(x + _TOLERANCE >= bleed_margin for x in margins),
              "box_containment": _contains(media,crop) and _contains(crop,bleed) and _contains(bleed,trim)}
    return {**output, "checks": checks, "state": "match" if all(checks.values()) else "geometry_mismatch"}


def _paint_boxes(page, box_state: str, *, retain_raw: bool = False):
    if box_state != "match":
        return "geometry_hold", (), ()
    shown = tuple(page.rect)
    if not all(map(math.isfinite, shown)):
        return "unsupported_paint_geometry", (), ()
    log = page.get_bboxlog()
    if len(log) > _PAINT_LOG_LIMIT:
        return "paint_operation_limit", (), ()
    boxes, raw_boxes = [], []
    for index, (kind, raw_box) in enumerate(log, 1):
        if kind not in ("fill-image", "fill-text", "stroke-text"):
            continue
        if len(raw_box) != 4 or not all(map(math.isfinite, raw_box)):
            return "unsupported_paint_geometry", (), ()
        a, b, c, d = raw_box
        if a > c or b > d:
            return "unsupported_paint_geometry", (), ()
        if retain_raw and a < c and b < d:
            raw_boxes.append((index, kind, raw_box))
        box = (max(a, shown[0]), max(b, shown[1]), min(c, shown[2]), min(d, shown[3]))
        if box[0] < box[2] and box[1] < box[3]:
            boxes.append((index, kind, box))
    return None, boxes, raw_boxes


def _overlap_page(page_number: int, error, boxes) -> dict:
    result = {"page": page_number, "findings": []}
    if error:
        return {**result, "status": error}
    images = [(operation, box) for operation, kind, box in boxes if kind == "fill-image"]
    texts = [(operation, box) for operation, kind, box in boxes if kind != "fill-image"]
    if not images or not texts:
        return {**result, "status": "no_text_image_pair"}
    if len(images) * len(texts) > _OVERLAP_PAIR_LIMIT:
        return {**result, "status": "paint_pair_limit"}
    count = 0
    tolerance = float(_TOLERANCE)
    for image_operation, image in images:
        for text_operation, text in texts:
            width = min(image[2], text[2]) - max(image[0], text[0])
            height = min(image[3], text[3]) - max(image[1], text[1])
            if width > tolerance and height > tolerance:
                count += 1
                if len(result["findings"]) < _FINDING_LIMIT:
                    result["findings"].append({"image_operation": image_operation,
                                               "text_operation": text_operation,
                                               "overlap_pt": [round(width, 4), round(height, 4)]})
    return {**result, "status": "possible_overlap" if count else "no_overlap",
            "intersection_count": count, "truncated": count > _FINDING_LIMIT}


def _safe_zone_page(doc, page, page_number: int, margin: float, error, boxes, pdf) -> dict:
    result = {"page": page_number, "findings": []}
    if error:
        return {**result, "status": error}
    _, raw_trim = _box(doc, page.xref, "TrimBox")
    if raw_trim is None:
        return {**result, "status": "unsupported_safe_area"}
    # Direct PDF boxes are bottom-left absolute; paint rectangles are top-left and crop-relative.
    trim = pdf.Rect(*map(float, raw_trim)) * page.transformation_matrix
    left, top, right, bottom = (trim.x0 + margin, trim.y0 + margin, trim.x1 - margin, trim.y1 - margin)
    if not all(map(math.isfinite, (left, top, right, bottom))) or left >= right or top >= bottom:
        return {**result, "status": "unsupported_safe_area"}
    if not boxes:
        return {**result, "status": "no_supported_paint"}
    count = 0
    for operation, kind, (a, b, c, d) in boxes:
        steps = {"left": left - a, "top": top - b, "right": c - right, "bottom": d - bottom}
        outside = {edge: round(delta, 4) for edge, delta in steps.items() if delta > float(_TOLERANCE)}
        if outside:
            count += 1
            if len(result["findings"]) < _FINDING_LIMIT:
                result["findings"].append({"operation": operation, "kind": kind, "outside_pt": outside})
    return {**result, "status": "possible_breach" if count else "no_breach",
            "breach_count": count, "truncated": count > _FINDING_LIMIT}


def _clipping_page(page, page_number: int, error, raw_boxes) -> dict:
    result = {"page": page_number, "findings": []}
    if error or not raw_boxes:
        return {**result, "status": error or "no_supported_paint"}
    left, top, right, bottom = page.rect
    tolerance = float(_TOLERANCE)
    count = 0
    for operation, kind, (a, b, c, d) in raw_boxes:
        steps = {"left": left - a, "top": top - b, "right": c - right, "bottom": d - bottom}
        outside = {edge: round(delta, 4) for edge, delta in steps.items() if delta > tolerance}
        if not outside:
            continue
        count += 1
        if len(result["findings"]) < _FINDING_LIMIT:
            disjoint = c <= left or d <= top or a >= right or b >= bottom
            result["findings"].append({"operation": operation, "kind": kind, "outside_pt": outside,
                                       "classification": ("fully_outside_crop" if disjoint else
                                                          "partially_outside_crop")})
    return {**result, "status": "possible_page_clipping" if count else "no_page_clipping",
            "clipping_count": count, "truncated": count > _FINDING_LIMIT}


def _content_pages(pages) -> tuple[int, ...]:
    if pages is None:
        return ()
    if (not isinstance(pages, tuple) or not 1 <= len(pages) <= _OVERLAP_PAGE_LIMIT
            or any(type(page) is not int or not 1 <= page <= _PAGES for page in pages)
            or len(set(pages)) != len(pages)):
        raise ValueError("Elect 1 to 16 distinct one-based PDF pages per content check.")
    return pages


def inspect_pdf(path: Path, receipt: str, width_mm: str, height_mm: str, bleed_mm: str,
                *, overlap_pages: tuple[int, ...] | None = None,
                safe_pages: tuple[int, ...] | None = None, safe_margin_mm: str | None = None,
                clipping_pages: tuple[int, ...] | None = None) -> dict:
    if not re.fullmatch("[a-f0-9]{64}", receipt):
        raise ValueError("Expected a lowercase SHA-256 receipt.")
    overlap_pages = _content_pages(overlap_pages)
    safe_pages = _content_pages(safe_pages)
    clipping_pages = _content_pages(clipping_pages)
    if bool(safe_pages) != (safe_margin_mm is not None):
        raise ValueError("Elect safe-zone pages and a positive margin together.")
    if safe_margin_mm is not None and not isinstance(safe_margin_mm, str):
        raise ValueError("Expected a plain millimetre margin.")
    safe_margin = float(_points(safe_margin_mm, positive=True)) if safe_margin_mm is not None else 0.0
    expected = (_points(width_mm, positive=True), _points(height_mm, positive=True),
                _points(bleed_mm, positive=False))
    raw = _snapshot(path)
    if sha256(raw).hexdigest() != receipt:
        raise ValueError("PDF no longer matches its receipt.")
    if not raw.startswith(b"%PDF-"):
        raise ValueError("Expected a PDF file.")
    try:
        import pymupdf
    except ImportError as error:
        raise ValueError("PDF inspection requires an existing PyMuPDF runtime.") from error
    overlap, safe, clipping = {}, {}, {}
    try:
        with pymupdf.open(stream=raw, filetype="pdf") as doc:
            if doc.is_encrypted or doc.needs_pass or doc.is_repaired or not 1 <= doc.page_count <= _PAGES or doc.xref_length() > 20000:
                raise ValueError("Encrypted, repaired, empty, or oversized PDF structure.")
            pages = [{"page": index + 1, **_page(doc, doc[index], expected)} for index in range(doc.page_count)]
            elected = sorted(set(overlap_pages + safe_pages + clipping_pages))
            if elected and elected[-1] > doc.page_count:
                raise ValueError("An elected PDF page is absent.")
            for number in elected:
                page = doc[number - 1]
                error, boxes, raw_boxes = _paint_boxes(page, pages[number - 1]["state"],
                                                     retain_raw=number in clipping_pages)
                if number in clipping_pages:
                    clipping[number] = _clipping_page(page, number, error, raw_boxes)
                if number in overlap_pages:
                    overlap[number] = _overlap_page(number, error, boxes)
                if number in safe_pages:
                    safe[number] = _safe_zone_page(doc, page, number, safe_margin, error, boxes, pymupdf)
    except (pymupdf.FileDataError, RuntimeError, InvalidOperation) as error:
        raise ValueError("PDF geometry cannot be checked.") from error
    reports = {}
    if overlap:
        overlap_hold = any(row["status"] not in ("no_overlap", "no_text_image_pair") for row in overlap.values())
        reports["content_overlap"] = {"pages": [overlap[number] for number in overlap_pages],
                                      "status": "hold" if overlap_hold else "no_overlap_found"}
    if safe:
        safe_hold = any(row["status"] not in ("no_breach", "no_supported_paint") for row in safe.values())
        reports["safe_zone"] = {"pages": [safe[number] for number in safe_pages], "margin_mm": safe_margin_mm,
                                "status": "hold" if safe_hold else "no_breach_found"}
    if clipping:
        clipping_hold = any(row["status"] != "no_page_clipping" for row in clipping.values())
        reports["page_boundary_clipping"] = {"pages": [clipping[number] for number in clipping_pages],
                                             "status": "hold" if clipping_hold else "no_page_clipping_found"}
    match = all(p["state"] == "match" for p in pages) and not any(r["status"] == "hold" for r in reports.values())
    return {"schema": "autobookforge.pdf-print-geometry.v1", "sha256": receipt, "bytes": len(raw),
            "page_count": len(pages), "status": "match" if match else "hold",
            "tolerance_pt": float(_TOLERANCE), "pages": pages, "print_certified": False, **reports}


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pdf", type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--trim-width-mm", required=True)
    parser.add_argument("--trim-height-mm", required=True)
    parser.add_argument("--minimum-bleed-mm", required=True)
    parser.add_argument("--check-content-overlap", type=int, action="append", metavar="PAGE")
    parser.add_argument("--check-safe-zone", type=int, action="append", metavar="PAGE")
    parser.add_argument("--safe-margin-mm")
    parser.add_argument("--check-page-boundary-clipping", type=int, action="append", metavar="PAGE")
    args = parser.parse_args(argv)
    try:
        report = inspect_pdf(args.pdf, args.sha256, args.trim_width_mm, args.trim_height_mm, args.minimum_bleed_mm,
                             overlap_pages=tuple(args.check_content_overlap) if args.check_content_overlap else None,
                             safe_pages=tuple(args.check_safe_zone) if args.check_safe_zone else None,
                             safe_margin_mm=args.safe_margin_mm,
                             clipping_pages=(tuple(args.check_page_boundary_clipping)
                                             if args.check_page_boundary_clipping else None))
    except (OSError, ValueError):
        print('{"status":"not_checked","print_certified":false}')
        return 2
    print(json.dumps(report))
    return 0 if report["status"] == "match" else 1


if __name__ == "__main__":
    raise SystemExit(main())
