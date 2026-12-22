"""Read-only, receipt-bound geometry check for plain local print PDFs."""
from __future__ import annotations

import argparse
from decimal import Decimal, InvalidOperation
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import stat
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))
from autobookforge.api.artifact_receipt import _identity, _regular_leaf

_LIMIT = 16 * 1024 * 1024
_PAGES = 500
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


def inspect_pdf(path: Path, receipt: str, width_mm: str, height_mm: str, bleed_mm: str) -> dict:
    if not re.fullmatch("[a-f0-9]{64}", receipt):
        raise ValueError("Expected a lowercase SHA-256 receipt.")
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
    try:
        with pymupdf.open(stream=raw, filetype="pdf") as doc:
            if doc.is_encrypted or doc.needs_pass or doc.is_repaired or not 1 <= doc.page_count <= _PAGES or doc.xref_length() > 20000:
                raise ValueError("Encrypted, repaired, empty, or oversized PDF structure.")
            pages = [{"page": index + 1, **_page(doc, doc[index], expected)} for index in range(doc.page_count)]
    except (pymupdf.FileDataError, RuntimeError, InvalidOperation) as error:
        raise ValueError("PDF geometry cannot be checked.") from error
    return {"schema": "autobookforge.pdf-print-geometry.v1", "sha256": receipt, "bytes": len(raw),
            "page_count": len(pages), "status": "match" if all(p["state"] == "match" for p in pages) else "hold",
            "tolerance_pt": float(_TOLERANCE), "pages": pages, "print_certified": False}


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pdf", type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--trim-width-mm", required=True)
    parser.add_argument("--trim-height-mm", required=True)
    parser.add_argument("--minimum-bleed-mm", required=True)
    args = parser.parse_args(argv)
    try:
        report = inspect_pdf(args.pdf, args.sha256, args.trim_width_mm, args.trim_height_mm, args.minimum_bleed_mm)
    except (OSError, ValueError):
        print('{"status":"not_checked","print_certified":false}')
        return 2
    print(json.dumps(report))
    return 0 if report["status"] == "match" else 1


if __name__ == "__main__":
    raise SystemExit(main())
