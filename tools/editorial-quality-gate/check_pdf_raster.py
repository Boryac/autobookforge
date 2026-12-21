"""Inspect local PDF raster *placements* for declared geometric DPI, not print quality."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import stat
import sys

import pymupdf


MAX_BYTES = 16 * 1024 * 1024
MAX_PAGES = 128
MAX_PLACEMENTS = 2048
PT_TOLERANCE = 0.1


def _local_pdf(path):
    path = path.absolute()
    if str(path).startswith(("//", "\\\\")) or path.suffix.lower() != ".pdf":
        raise ValueError("choose an ordinary local PDF")
    for part in [path, *path.parents]:
        attrs = part.lstat()
        if stat.S_ISLNK(attrs.st_mode) or getattr(attrs, "st_file_attributes", 0) & 0x400:
            raise ValueError("links and reparse points are not inspected")
    if not path.is_file():
        raise ValueError("choose an ordinary local PDF")
    return path


def _placement(image, viewport, minimum):
    result = {"state": "unmeasurable"}
    try:
        w, h = image["width"], image["height"]
        a, b, c, d, e, f = image["transform"]
        reported = tuple(image["bbox"])
        if not (type(w) is int and type(h) is int and w > 0 and h > 0
                and len(reported) == 4 and all(map(math.isfinite, (a, b, c, d, e, f, *reported)))):
            return result
    except (KeyError, TypeError, ValueError, OverflowError):
        return result
    points = [(e, f), (a + e, b + f), (c + e, d + f), (a + c + e, b + d + f)]
    if not all(math.isfinite(v) for xy in points for v in xy):
        return result
    xs, ys = zip(*points)
    bounds = pymupdf.Rect(min(xs), min(ys), max(xs), max(ys))
    if any(abs(i - j) > PT_TOLERANCE for i, j in zip(bounds, reported)):
        return result
    result.update(pixels=[w, h], bbox_pt=[round(v, 3) for v in bounds])
    xlen, ylen = math.hypot(a, b), math.hypot(c, d)
    if min(xlen, ylen) <= 1e-6 or not math.isfinite(xlen + ylen):
        return result
    coverage = bounds & viewport
    if coverage.is_empty:
        return {**result, "state": "outside_visible_page"}
    visible = viewport + (-PT_TOLERANCE, -PT_TOLERANCE, PT_TOLERANCE, PT_TOLERANCE)
    if not all(visible.contains(pymupdf.Point(xy)) for xy in points):
        return {**result, "state": "page_cropped"}
    dot = (a / xlen) * (c / ylen) + (b / xlen) * (d / ylen)
    if abs(dot) > 1e-4:
        return {**result, "state": "skew_hold"}
    dpi = [w * 72 / xlen, h * 72 / ylen]
    if not all(map(math.isfinite, dpi)):
        return result
    return {**result, "state": "meets_requested_dpi" if min(dpi) >= minimum else "below_requested_dpi",
            "axis_lengths_pt": [round(xlen, 3), round(ylen, 3)],
            "dpi": [round(v, 2) for v in dpi]}


def inspect(path, expect, minimum):
    if not isinstance(expect, str) or not re.fullmatch(r"[0-9a-fA-F]{64}", expect):
        raise ValueError("expected 64-hex SHA-256")
    if isinstance(minimum, bool) or not math.isfinite(minimum) or not 1 <= minimum <= 2400:
        raise ValueError("requested DPI must be 1–2400")
    with _local_pdf(Path(path)).open("rb") as file:
        payload = file.read(MAX_BYTES + 1)
    if len(payload) > MAX_BYTES or not payload.startswith(b"%PDF-"):
        raise ValueError("invalid or oversized PDF")
    observed = hashlib.sha256(payload).hexdigest()
    if observed != expect.lower():
        raise ValueError("PDF SHA-256 mismatch")
    placements = []
    rotated_pages = []
    with pymupdf.open(stream=payload, filetype="pdf") as doc:
        if doc.is_encrypted or doc.is_repaired or not 1 <= len(doc) <= MAX_PAGES:
            raise ValueError("unsupported PDF")
        for page in doc:
            # MuPDF gives image coordinates in the unrotated page space.
            viewport = page.rect * page.derotation_matrix
            if viewport.is_empty or not all(map(math.isfinite, viewport)):
                raise ValueError("invalid page viewport")
            if page.rotation:
                rotated_pages.append(page.number + 1)
            for ordinal, image in enumerate(page.get_image_info(hashes=False, xrefs=False), 1):
                if len(placements) >= MAX_PLACEMENTS:
                    raise ValueError("too many raster placements")
                item = _placement(image, viewport, minimum)
                placements.append({"page": page.number + 1, "placement": ordinal, **item})
        pages = len(doc)
    states = sorted({item["state"] for item in placements} - {"meets_requested_dpi"})
    if not placements:
        states.append("no_reported_raster")
    return {
        "schema_version": 1, "sha256": observed, "requested_minimum_dpi": minimum,
        "passes_reported_placement_checks": not states, "pages": pages,
        "rotated_pages": rotated_pages, "placements": placements, "holds": states,
        "limits": "Geometry of renderer-reported image footprints against the PDF page crop only. "
                  "Does not determine arbitrary clipping paths, occlusion, vector quality, physical ink/trim, "
                  "or print certification. No OCR, text extraction, image export, or network use.",
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pdf", type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--minimum-dpi", type=float, required=True)
    args = parser.parse_args()
    try:
        result = inspect(args.pdf, args.sha256, args.minimum_dpi)
    except (ValueError, OSError, RuntimeError) as exc:
        print(f"PDF raster inspection failed: {exc.args[0] if isinstance(exc, ValueError) else type(exc).__name__}", file=sys.stderr)
        return 2
    print(json.dumps(result, indent=2))
    return 0 if result["passes_reported_placement_checks"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
