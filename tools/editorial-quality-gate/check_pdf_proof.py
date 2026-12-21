"""Check geometric/text evidence in a local PDF proof, not print certification."""
import argparse
import json
import math
from pathlib import Path
import sys

import pymupdf

MAX_BYTES = 16 * 1024 * 1024
MAX_PAGES = 128
MAX_WORDS = 200_000
TOLERANCE = 0.5
PT_PER_MM = 72 / 25.4


def inspect(path: Path, width_mm: float, height_mm: float, sentinels=(), image_page=None):
    if (not path.is_file() or path.is_symlink() or path.suffix.lower() != ".pdf"
            or str(path.resolve()).startswith(("\\\\", "//"))):
        raise ValueError("choose an ordinary local .pdf")
    if not all(math.isfinite(x) and 20 <= x <= 1000 for x in (width_mm, height_mm)):
        raise ValueError("page dimensions must be 20–1000 mm")
    if len(sentinels) > 12 or any(
        not s.strip() or len(s) > 80 or not s.isprintable() for s in sentinels
    ) or len(set(sentinels)) != len(sentinels):
        raise ValueError("use up to 12 unique, printable sentinels (80 characters each)")
    if image_page is not None and not 1 <= image_page <= MAX_PAGES:
        raise ValueError("invalid image page")
    with path.open("rb") as source:
        payload = source.read(MAX_BYTES + 1)
    if len(payload) > MAX_BYTES or not payload.startswith(b"%PDF-"):
        raise ValueError("not a bounded PDF (max 16 MiB)")
    with pymupdf.open(stream=payload, filetype="pdf") as doc:
        if doc.is_encrypted or doc.is_repaired or not 1 <= len(doc) <= MAX_PAGES:
            raise ValueError("encrypted, damaged, or unsupported PDF page count")
        if image_page is not None and image_page > len(doc):
            raise ValueError("image page is outside document")
        geometry = []
        sentinel_positions = [[] for _ in sentinels]
        match_counts = [0 for _ in sentinels]
        word_total = 0
        failures = set()
        warnings = set()
        for page_index, page in enumerate(doc, 1):
            media = page.mediabox
            crop = page.cropbox
            for box in (media, crop):
                if abs(box.width - width_mm * PT_PER_MM) > TOLERANCE or abs(
                    box.height - height_mm * PT_PER_MM
                ) > TOLERANCE:
                    failures.add("page_size_mismatch")
            if page.rotation:
                failures.add("unexpected_rotation")
            words = page.get_text("words")
            word_total += len(words)
            if word_total > MAX_WORDS:
                raise ValueError("proof text exceeds inspection limit")
            body = " ".join(word[4] for word in words)
            images = page.get_image_info()
            visible = 0
            for image in images:
                bbox = pymupdf.Rect(image["bbox"])
                intersection = bbox & page.rect
                if intersection.get_area() > 0 and image["width"] > 0 and image["height"] > 0:
                    visible += 1
            if not words and not visible:
                warnings.add("no_extracted_text_or_visible_raster")
            if visible == 0 and image_page == page_index:
                failures.add("expected_raster_not_found")
            outside = sum(
                1 for word in words
                if not pymupdf.Rect(page.rect + (-TOLERANCE, -TOLERANCE, TOLERANCE, TOLERANCE))
                .contains(pymupdf.Rect(word[:4]))
            )
            if outside:
                failures.add("extractable_text_outside_page")
            geometry.append({
                "page": page_index, "media_points": [round(media.width, 3), round(media.height, 3)],
                "crop_points": [round(crop.width, 3), round(crop.height, 3)],
                "visible_raster_placements": visible, "extractable_words": len(words),
                "out_of_bounds_words": outside,
            })
            for i, sentinel in enumerate(sentinels):
                offset = body.find(sentinel)
                match_counts[i] += body.count(sentinel)
                if offset >= 0 and not sentinel_positions[i]:
                    sentinel_positions[i].append((page_index, offset))
        if any(count != 1 for count in match_counts):
            failures.add("sentinel_missing_or_repeated")
        elif any(a[0] >= b[0] for a, b in zip(sentinel_positions, sentinel_positions[1:])):
            failures.add("sentinel_order_mismatch")
        return {
            "schema_version": 1, "passed": not failures, "page_count": len(doc),
            "geometry": geometry, "sentinel_match_counts": match_counts,
            "sentinel_pages": [p[0][0] if p else None for p in sentinel_positions],
            "failures": sorted(failures), "warnings": sorted(warnings),
            "scope": "Local PDF proof inspection only. No physical print certification, bleed or color approval, "
                     "typographic judgment, or claim that premium EPUB layout carried over.",
        }


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("pdf", type=Path)
    cli.add_argument("--width-mm", type=float, default=148)
    cli.add_argument("--height-mm", type=float, default=210)
    cli.add_argument("--sentinel", action="append", default=[], help="unique fixture phrase in document order")
    cli.add_argument("--image-page", type=int, help="require renderer-reported raster placement on page N")
    options = cli.parse_args()
    try:
        report = inspect(options.pdf, options.width_mm, options.height_mm, options.sentinel, options.image_page)
    except (ValueError, OSError, RuntimeError) as exc:
        print(f"PDF inspection failed: {type(exc).__name__}", file=sys.stderr)
        return 2
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
