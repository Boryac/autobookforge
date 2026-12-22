"""Read-only exact sequence check for native visible ASCII Page N footer spans."""
from __future__ import annotations

import argparse
from hashlib import sha256
import json
from math import isfinite
from pathlib import Path
import re

from check_pdf_print_geometry import _NUMBER, _PAGES, _TOLERANCE, _box, _contains, _points, _snapshot

_FOLIO = re.compile(r"Page ([1-9][0-9]{0,4})", re.ASCII)
_HASH = re.compile(r"[0-9a-f]{64}", re.ASCII)
_INSPECTED_PAGES = 64
_TRACE_SPANS = 4096
_TRACE_CHARS = 131072


def _inspect_page(doc, page, number, expected, band, pdf) -> dict:
    result = {"pdf_page": number, "expected": expected}
    kind, unit = doc.xref_get_key(page.xref, "UserUnit")
    unit_ok = kind == "null" or (kind in ("int", "float") and _NUMBER.fullmatch(unit) and float(unit) == 1)
    _, media = _box(doc, page.xref, "MediaBox")
    _, crop = _box(doc, page.xref, "CropBox")
    _, trim = _box(doc, page.xref, "TrimBox")
    if (not unit_ok or page.rotation or not all((media, crop, trim))
            or not _contains(media, crop) or not _contains(crop, trim)):
        return {**result, "status": "unsupported_geometry"}
    trim_rect = pdf.Rect(*map(float, trim)) * page.transformation_matrix
    if not all(map(isfinite, trim_rect)) or not 0 < band < trim_rect.height:
        return {**result, "status": "unsupported_geometry"}
    footer_top = trim_rect.y1 - band
    trace = page.get_texttrace()
    if len(trace) > _TRACE_SPANS or sum(len(span["chars"]) for span in trace) > _TRACE_CHARS:
        return {**result, "status": "trace_limit"}
    tolerance = float(_TOLERANCE)
    found, out_of_band = [], False
    for span in trace:
        if (span["type"] != 0 or not 0 < span["opacity"] <= 1 or span["dir"] != (1.0, 0.0)
                or not 6 <= len(span["chars"]) <= 10):
            continue
        ascii_codes = [glyph[0] for glyph in span["chars"]]
        if not all(type(code) is int and 32 <= code < 127 for code in ascii_codes):
            continue
        matched = _FOLIO.fullmatch("".join(map(chr, ascii_codes)))
        if not matched:
            continue
        left, top, right, bottom = span["bbox"]
        if (not all(map(isfinite, (left, top, right, bottom))) or left >= right or top >= bottom
                or left < trim_rect.x0 - tolerance or right > trim_rect.x1 + tolerance
                or top < footer_top - tolerance or bottom > trim_rect.y1 + tolerance):
            out_of_band = True
            continue
        found.append(int(matched[1]))
    if not found:
        return {**result, "status": "out_of_band" if out_of_band else "missing"}
    if len(found) > 1:
        return {**result, "status": "duplicate", "count": len(found)}
    return {**result, "status": "match" if found[0] == expected else "wrong_number", "observed": found[0]}


def inspect_folios(path: Path, receipt: str, *, first_page: int, last_page: int,
                   first_number: int, band_mm: str) -> dict:
    if not isinstance(receipt, str) or not _HASH.fullmatch(receipt):
        raise ValueError("Expected a lowercase SHA-256 receipt.")
    if (any(type(value) is not int for value in (first_page, last_page, first_number))
            or not 1 <= first_page <= last_page <= _PAGES
            or last_page - first_page >= _INSPECTED_PAGES
            or not 1 <= first_number <= first_number + (last_page - first_page) <= 99999):
        raise ValueError("Supply at most 64 consecutive one-based physical pages and a positive first folio.")
    if not isinstance(band_mm, str):
        raise ValueError("Expected an exact positive footer-band millimetre dimension.")
    band = float(_points(band_mm, positive=True))
    if not 1 <= band <= 144:
        raise ValueError("Footer band is outside supported height.")
    data = _snapshot(path)
    if sha256(data).hexdigest() != receipt or not data.startswith(b"%PDF-"):
        raise ValueError("PDF bytes do not match the expected PDF receipt.")
    try:
        import pymupdf
    except ImportError as error:
        raise ValueError("PDF inspection requires an existing PyMuPDF runtime.") from error
    try:
        with pymupdf.open(stream=data, filetype="pdf") as doc:
            if (doc.is_encrypted or doc.needs_pass or doc.is_repaired or not last_page <= doc.page_count <= _PAGES
                    or doc.xref_length() > 20000):
                raise ValueError("Encrypted, repaired, absent page, or oversized PDF structure.")
            pages = [_inspect_page(doc, doc[number - 1], number, first_number + number - first_page, band, pymupdf)
                     for number in range(first_page, last_page + 1)]
    except (pymupdf.FileDataError, RuntimeError) as error:
        raise ValueError("PDF folios cannot be checked.") from error
    return {"schema": "autobookforge.pdf-visible-folio.v1", "sha256": receipt, "bytes": len(data),
            "footer_band_mm": band_mm, "status": "match" if all(row["status"] == "match" for row in pages) else "hold",
            "pages": pages, "print_certified": False}


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pdf", type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--first-page", type=int, required=True)
    parser.add_argument("--last-page", type=int, required=True)
    parser.add_argument("--first-number", type=int, required=True)
    parser.add_argument("--footer-band-mm", required=True)
    args = parser.parse_args(argv)
    try:
        report = inspect_folios(args.pdf, args.sha256, first_page=args.first_page, last_page=args.last_page,
                                first_number=args.first_number, band_mm=args.footer_band_mm)
    except (ValueError, OSError):
        print('{"status":"not_checked","print_certified":false}')
        return 2
    print(json.dumps(report))
    return 0 if report["status"] == "match" else 1


if __name__ == "__main__":
    raise SystemExit(main())
