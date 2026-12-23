"""Report source-limited artwork PPI for a pinned local cover-pair receipt."""
import argparse
from decimal import Decimal
from hashlib import sha256
import json
from pathlib import Path

from check_asset_print_quality import MM_PER_INCH, _mm, _safe_local
from check_publisher_asset import unique_fields
from prepare_registered_figure import DIGEST, KEY, read_regular
from review_cover_candidates import evaluate


def _ints(value, length):
    return isinstance(value, list) and len(value) == length and all(type(n) is int for n in value)


def _axes(values):
    return dict(zip(("horizontal", "vertical"), (f"{value:.2f}" for value in values), strict=True))


def inspect_artwork(receipt, receipt_sha256, candidate_id):
    receipt = Path(receipt)
    _safe_local(receipt)
    if (receipt.suffix.lower() != ".json" or not isinstance(receipt_sha256, str)
            or not DIGEST.fullmatch(receipt_sha256) or not isinstance(candidate_id, str)
            or not KEY.fullmatch(candidate_id)):
        raise ValueError("use a local cover receipt, exact receipt digest, and candidate ID")
    raw = read_regular(receipt, 16 * 1024)
    if sha256(raw).hexdigest() != receipt_sha256:
        raise ValueError("cover receipt digest differs")
    record = json.loads(raw.decode("utf8"), object_pairs_hook=unique_fields)
    if (not isinstance(record, dict) or record.get("schema") != "autobookforge.registered-cover-pair-receipt.v1"
            or not isinstance(record.get("candidates"), list) or not 2 <= len(record["candidates"]) <= 3
            or not all(isinstance(row, dict) for row in record["candidates"])
            or not all(isinstance(record.get(key), str) and DIGEST.fullmatch(record[key])
                       for key in ("source_sha256", "evidence_sha256", "brief_sha256"))):
        raise ValueError("invalid pinned cover preparation receipt")

    matches = [row for row in record["candidates"] if row.get("id") == candidate_id]
    if len(matches) != 1:
        raise ValueError("expected one selected cover candidate")
    row = matches[0]
    review = evaluate(receipt.absolute().parent / "brief.json")
    chosen = next((item for item in review["candidates"] if item["id"] == candidate_id), None)
    if (review["brief_sha256"] != record["brief_sha256"] or chosen is None
            or (chosen["png"], chosen["sha256"]) != (row.get("png"), row.get("sha256"))
            or chosen["pixels"] != record.get("candidate_pixels")):
        raise ValueError("cover candidate, brief, or raster dimensions differ from the receipt")

    source, crop, rect = record.get("source_pixels"), row.get("source_crop"), row.get("art_rect")
    if not (_ints(source, 2) and _ints(crop, 4) and _ints(rect, 4)):
        raise ValueError("invalid declared artwork geometry")
    sw, sh = source
    x0, y0, x1, y1 = crop
    x, y, aw, ah = rect
    cw, ch = chosen["pixels"]
    if not (0 <= x0 < x1 <= sw <= 8192 and 0 <= y0 < y1 <= sh <= 8192
            and 0 <= x < x + aw <= cw and 0 <= y < y + ah <= ch):
        raise ValueError("declared artwork geometry exceeds source or cover bounds")

    mmw, mmh = map(_mm, review["placement_mm"])
    covered = (MM_PER_INCH * cw / mmw, MM_PER_INCH * ch / mmh)
    source_crop_size = (x1 - x0, y1 - y0)
    artwork_size = (aw, ah)
    # Limit effective resolution by sampled source pixels as well as output pixels.
    effective = tuple(ppi * Decimal(min(original, placed)) / placed
                      for ppi, original, placed in zip(covered, source_crop_size, artwork_size, strict=True))
    return {
        "schema": "autobookforge.registered-cover-artwork-advisory.v1",
        "candidate_id": candidate_id, "candidate_sha256": chosen["sha256"],
        "receipt_sha256": receipt_sha256, "brief_sha256": record["brief_sha256"],
        "source_sha256": record["source_sha256"], "evidence_sha256": record["evidence_sha256"],
        "source_crop": crop, "candidate_art_rect": rect,
        "target_ppi": review["target_ppi"], "overall_cover_ppi": _axes(covered),
        "source_limited_artwork_ppi": _axes(effective),
        "meets_declared_artwork_ppi_target": min(effective) >= review["target_ppi"],
        "cropped": crop != [0, 0, sw, sh],
        "upscaled": any(original < placed for original, placed in zip(source_crop_size, artwork_size, strict=True)),
        "artwork_geometry_independently_verified": False,
        "publication_approved": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipt")
    parser.add_argument("--receipt-sha256", required=True)
    parser.add_argument("--candidate-id", required=True)
    try:
        print(json.dumps(inspect_artwork(**vars(parser.parse_args())), ensure_ascii=False))
    except (OSError, ValueError, OverflowError, RecursionError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
