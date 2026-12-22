"""Create a two-page, exact-art digital spread proof; no imposition or print approval."""
from __future__ import annotations

import argparse
from decimal import Decimal
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path

from PIL import Image

from archive_epub_delivery import _digest, _local, _write_new
from check_pdf_print_geometry import _points, inspect_pdf
from editorial_proposal import read_bounded

_SOURCE_BYTES = 8 * 1024 * 1024
_PDF_BYTES = 16 * 1024 * 1024
_MAX_PIXELS = 8_000_000
_SCHEMA = "autobookforge.authored-spread-pdf.v1"


def _sha(value: bytes) -> str:
    return sha256(value).hexdigest()


def _prepare(source: Path, source_sha: str, width_mm: str, height_mm: str):
    if source.suffix.lower() != ".png":
        raise ValueError("Select the exact authored RGB spread PNG.")
    width = _points(width_mm, positive=True)
    height = _points(height_mm, positive=True)
    if not (100 <= width <= 1000 and 100 <= height <= 1400):
        raise ValueError("Leaf dimensions exceed the supported proof range.")
    raw = read_bounded(_local(source), _SOURCE_BYTES)
    if _sha(raw) != _digest(source_sha):
        raise ValueError("Spread PNG changed after source selection.")
    try:
        with Image.open(BytesIO(raw), formats=("PNG",)) as header:
            x, y = header.size
            if (header.mode != "RGB" or getattr(header, "n_frames", 1) != 1
                or "transparency" in header.info or "icc_profile" in header.info
                or ("srgb" not in header.info and ({"gamma","chromaticity"} & header.info.keys()))
                or x % 2 or not (192 <= x <= 8192 and 96 <= y <= 8192 and x*y <= _MAX_PIXELS)):
                raise ValueError("Need a bounded, static, opaque, unprofiled or sRGB PNG with even width and no separate ICC profile.")
            if Decimal(width_mm)*y != Decimal(height_mm)*(x//2):
                raise ValueError("Source aspect must exactly match twice the selected leaf trim; no crop or scaling distortion.")
            header.verify()
        with Image.open(BytesIO(raw), formats=("PNG",)) as image:
            if image.getexif().get(274, 1) != 1:
                raise ValueError("The author must supply already-oriented spread artwork.")
            image.load()
            boxes = ((0, 0, x//2, y), (x//2, 0, x, y))
            halves = tuple(image.crop(coords).tobytes() for coords in boxes)
    except (OSError, SyntaxError, Image.DecompressionBombError) as exc:
        raise ValueError("Spread PNG failed full local decode.") from exc
    plan = {
        "schema": _SCHEMA, "source_sha256": source_sha, "source_bytes": len(raw),
        "source_pixels": [x, y], "seam_source_x_px": x//2,
        "leaf_trim_mm": [format(Decimal(width_mm).normalize(), "f"), format(Decimal(height_mm).normalize(), "f")],
        "effective_ppi": round(float(Decimal("25.4")*(x//2)/Decimal(width_mm)), 3),
        "bleed_mm": "0", "imposition": "none", "print_certified": False,
        "pages": [
            {"position": side, "page": i, "source_box_px": list(coords), "rgb_sha256": _sha(pixels)}
            for i, (side, coords, pixels) in enumerate(zip(("left", "right"), boxes, halves, strict=True), 1)
        ],
    }
    canonical = json.dumps(plan, sort_keys=True, ensure_ascii=True, separators=(",", ":")).encode("ascii")
    return {**plan, "accept": _sha(canonical)}, halves, float(width), float(height)


def authored_spread(source: Path, source_sha: str, width_mm: str, height_mm: str, *,
                    output: Path | None = None, accept: str | None = None) -> dict:
    plan, halves, width, height = _prepare(source, source_sha, width_mm, height_mm)
    if output is None:
        if accept is not None:
            raise ValueError("An acceptance pin requires a new PDF destination.")
        return {**plan, "state": "preview"}
    if accept != plan["accept"]:
        raise ValueError("Spread source or geometry changed; preview and confirm again.")
    try:
        import pymupdf as pdf
    except ImportError as error:
        raise ValueError("An existing local PyMuPDF runtime is required.") from error
    leaf_px, height_px = plan["seam_source_x_px"], plan["source_pixels"][1]
    receipt = {}

    def build(stage):
        with pdf.open() as document:
            document.set_metadata({"title": "Authored facing spread proof",
                                   "subject": "Digital layout proof; not a print imposition."})
            for pixels in halves:
                page = document.new_page(width=width, height=height)
                for box in ("CropBox", "TrimBox", "BleedBox"):
                    document.xref_set_key(page.xref, box, f"[0 0 {width:.6f} {height:.6f}]")
                raster = pdf.Pixmap(pdf.csRGB, leaf_px, height_px, pixels, 0)
                page.insert_image(page.rect, pixmap=raster, keep_proportion=False)
            document.save(stage, garbage=3, deflate=True)
        raw = read_bounded(stage, _PDF_BYTES)
        digest = _sha(raw)
        if inspect_pdf(stage, digest, width_mm, height_mm, "0")["status"] != "match":
            raise ValueError("Generated proof did not round-trip geometry.")
        with pdf.open(stream=raw, filetype="pdf") as reopened:
            if reopened.page_count != 2:
                raise ValueError("Generated spread lost its two sequential leaves.")
            for page, expected in zip(reopened, plan["pages"], strict=True):
                images = page.get_images(full=True)
                placements = page.get_image_rects(images[0][0]) if len(images) == 1 else ()
                if (len(placements) != 1 or page.rotation or page.get_links()
                    or any(abs(a-b) > .01 for a,b in zip(placements[0], page.rect, strict=True))):
                    raise ValueError("Each leaf must contain exactly one uncropped full-trim image.")
                embedded = pdf.Pixmap(reopened, images[0][0])
                if ((embedded.width, embedded.height, embedded.n) != (leaf_px, height_px, 3)
                    or _sha(embedded.samples) != expected["rgb_sha256"]):
                    raise ValueError("Embedded spread pixels do not match the selected source half.")
        receipt.update(output_sha256=digest, output_bytes=len(raw))

    _write_new(output, ".pdf", build)
    return {**plan, **receipt, "state": "written"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--width-mm", required=True, help="One page's trim width")
    parser.add_argument("--height-mm", required=True)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--accept", help="Exact confirmation pin from the preview")
    args = parser.parse_args()
    try:
        result = authored_spread(args.source,args.sha256,args.width_mm,args.height_mm,
                                 output=args.output,accept=args.accept)
    except (OSError,ValueError,RuntimeError) as exc:
        parser.exit(2,f"Spread not written: {exc}\n")
    print(json.dumps(result,ensure_ascii=False,indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
