"""Inspect one explicit image at a declared print size; advisory, not publication approval."""
import argparse
from decimal import Decimal, InvalidOperation
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import re
import stat

from PIL import Image

from prepare_registered_figure import DIGEST, leaf, read_regular

MAX_BYTES = 8 * 1024 * 1024
MAX_PIXELS = 16_000_000
MM_PER_INCH = Decimal("25.4")


def _safe_local(path: Path) -> None:
    if str(path).startswith(("\\\\", "//")) or not leaf(path.name):
        raise ValueError("expected an explicit local file with a simple filename")
    folder = path.absolute().parent
    if any(p.is_symlink() or (getattr(p.lstat(), "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT)
           for p in (folder, *folder.parents)):
        raise ValueError("locations must not use symbolic links or reparse points")


def _mm(value: str) -> Decimal:
    if not isinstance(value, str) or not re.fullmatch(r"[0-9]{1,4}(?:\.[0-9]{1,8})?", value):
        raise ValueError("placement size must be a decimal string in millimetres")
    try:
        out = Decimal(value)
    except InvalidOperation as exc:
        raise ValueError("placement size must be a decimal string in millimetres") from exc
    if not out.is_finite() or not Decimal("1") <= out <= Decimal("2000"):
        raise ValueError("placement dimensions must be 1–2000 mm with at most eight decimal digits")
    return out


def inspect_image(source: Path, expected_sha256: str, *, width_mm: str, height_mm: str, target_ppi: int) -> dict:
    _safe_local(source)
    suffix = source.suffix.lower()
    expected_format = {".png":"PNG", ".jpg":"JPEG", ".jpeg":"JPEG"}.get(suffix)
    if not expected_format or not isinstance(expected_sha256, str) or not DIGEST.fullmatch(expected_sha256):
        raise ValueError("expected an explicit PNG/JPEG and exact lowercase SHA-256")
    if type(target_ppi) is not int or not 1 <= target_ppi <= 2400:
        raise ValueError("target PPI must be an integer from 1 to 2400")
    mm_w, mm_h = _mm(width_mm), _mm(height_mm)
    original = read_regular(source, MAX_BYTES)
    digest = sha256(original).hexdigest()
    if digest != expected_sha256:
        raise ValueError("selected image digest differs from the declared input")
    warnings = []
    try:
        with Image.open(BytesIO(original), formats=("PNG", "JPEG")) as probe:
            px_w, px_h = probe.size
            if (probe.format != expected_format or max(px_w, px_h) > 8192
                    or px_w * px_h > MAX_PIXELS or getattr(probe, "is_animated", False)
                    or probe.get_format_mimetype() == "image/apng"):
                raise ValueError("expected a bounded static PNG/JPEG matching its filename")
            probe.verify()
        with Image.open(BytesIO(original), formats=("PNG", "JPEG")) as image:
            image.load()
            band_names = list(image.getbands())
            extrema = image.getextrema()
            if len(band_names) == 1:
                extrema = [extrema]
            alpha = None
            if "A" in band_names:
                alpha = image.getchannel("A").getextrema()
            elif "transparency" in image.info:
                with image.convert("RGBA") as decoded:
                    alpha = decoded.getchannel("A").getextrema()
            icc = image.info.get("icc_profile")
            orientation = image.getexif().get(274, 1)
            if type(orientation) is not int or orientation not in range(1, 9):
                warnings.append("unknown-exif-orientation-check-placement")
                orientation = None
            elif orientation != 1:
                warnings.append("exif-orientation-check-placement")
            report = {
                "format": expected_format, "mode": image.mode, "static": True, "fully_decoded": True,
                "stored_pixels": [px_w, px_h], "stored_band_extrema": dict(zip(band_names, extrema)),
                "alpha": {"present": alpha is not None, "range": alpha, "nonopaque": bool(alpha and alpha[0] < 255)},
                "icc": {"present": bool(icc), "byte_count": len(icc) if icc else 0,
                        "sha256": sha256(icc).hexdigest() if icc else None, "profile_validated": False},
                "exif_orientation": orientation,
            }
    except (OSError, SyntaxError, Image.DecompressionBombError) as exc:
        raise ValueError("cannot fully decode selected PNG/JPEG") from exc
    placed_w, placed_h = (px_h, px_w) if orientation in (5, 6, 7, 8) else (px_w, px_h)
    effective = (MM_PER_INCH * placed_w / mm_w, MM_PER_INCH * placed_h / mm_h)
    enough = min(effective) >= target_ppi
    if not enough:
        warnings.append("below-declared-ppi-on-one-or-both-axes")
    ratio = Decimal(placed_w) * mm_h / (Decimal(placed_h) * mm_w)
    if abs(ratio - 1) > Decimal("0.01"):
        warnings.append("placement-aspect-differs-from-image")
    if report["alpha"]["nonopaque"]:
        warnings.append("nonopaque-pixels-proof-on-intended-paper")
    if not report["icc"]["present"]:
        warnings.append("no-embedded-icc-profile")
    return {
        "schema": "autobookforge.asset-print-advisory.v1",
        "source": source.name, "source_sha256": digest, "source_bytes": len(original),
        "image": report, "measured_pixels": [placed_w, placed_h],
        "placement_mm": [format(mm_w, "f"), format(mm_h, "f")], "target_ppi": target_ppi,
        "effective_ppi": {"horizontal": f"{effective[0]:.2f}", "vertical": f"{effective[1]:.2f}"},
        "meets_declared_ppi_target": enough, "advisories": warnings,
        "publication_approved": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path, help="new local JSON advisory")
    parser.add_argument("--sha256", required=True, dest="expected_sha256")
    parser.add_argument("--width-mm", required=True)
    parser.add_argument("--height-mm", required=True)
    parser.add_argument("--target-ppi", required=True, type=int)
    opts = parser.parse_args()
    try:
        _safe_local(opts.output)
        if opts.output.suffix.lower() != ".json":
            raise ValueError("output must be a new local JSON file")
        if opts.output.exists() or opts.output.is_symlink():
            raise FileExistsError(opts.output)
        report = inspect_image(opts.source, opts.expected_sha256, width_mm=opts.width_mm,
                               height_mm=opts.height_mm, target_ppi=opts.target_ppi)
        payload = (json.dumps(report, ensure_ascii=False, indent=2, allow_nan=False) + "\n").encode("utf8")
        with opts.output.open("xb") as stream:
            stream.write(payload)
    except (OSError, ValueError, OverflowError) as exc:
        parser.error(str(exc))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
