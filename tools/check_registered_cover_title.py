"""Measure actual flat-field title and byline ink on a pinned generated registered cover."""
import argparse
from io import BytesIO
import json
from pathlib import Path
from hashlib import sha256

from PIL import Image, ImageChops
from prepare_registered_cover_pair import WIDTH, HEIGHT, PAPER, INK, SUB, DARK, LIGHT
from prepare_registered_figure import read_regular, line
from review_cover_candidates import evaluate

ZONES = {"contained-plate": ((100, 126, 860, 412), PAPER, INK),
         "full-width-panel": ((106, 646, 852, 1056), DARK, LIGHT),
         "gallery-colophon": ((80, 1050, 880, 1260), PAPER, INK)}


BYLINE_ZONES = {"contained-plate": ((114, 1156, 846, 1314), PAPER, SUB),
                "full-width-panel": ((112, 1186, 846, 1339), DARK, LIGHT),
                "gallery-colophon": ((80, 1350, 880, 1450), PAPER, SUB)}


def _luminance(rgb):
    def linear(n):
        f = n / 255
        return f / 12.92 if f <= .04045 else ((f + .055) / 1.055) ** 2.4
    return sum(w * linear(n) for w, n in zip((.2126, .7152, .0722), rgb))


def _field(image, palette, placement, margin, label):
    zone, paper, ink = palette
    findings = []
    with image.crop(zone) as region, Image.new("RGB", region.size, paper) as plain:
        with ImageChops.difference(region, plain) as delta:
            bounds = delta.getbbox()
        colors = region.getcolors(2048)
    distances, box, contrast = None, None, None
    if not bounds or not colors or not any(pixel == ink for _, pixel in colors):
        findings.append(f"{label}-field-or-solid-ink-not-observed")
    elif not all(all(min(a, b) <= n <= max(a, b) for n, a, b in zip(pixel, paper, ink))
                 for _, pixel in colors):
        findings.append(f"unexpected-{label}-field-colors")
    else:
        box = [bounds[i] + zone[i % 2] for i in range(4)]
        if (bounds[0] == 0 or bounds[1] == 0 or bounds[2] == zone[2]-zone[0]
                or bounds[3] == zone[3]-zone[1]):
            findings.append("ink-touches-measurement-field-edge" if label == "title"
                            else "byline-ink-touches-measurement-field-edge")
        w, h = map(float, placement)
        distances = [box[0]*w/WIDTH, box[1]*h/HEIGHT, (WIDTH-box[2])*w/WIDTH, (HEIGHT-box[3])*h/HEIGHT]
        if min(distances) < margin:
            findings.append(f"{label}-crosses-requested-safe-margin")
        hi, lo = sorted((_luminance(paper), _luminance(ink)), reverse=True)
        contrast = round((hi + .05) / (lo + .05), 2)
    return {
        "ink_box_px": box, "safe_margin_mm": margin,
        "edge_clearance_mm_left_top_right_bottom": [round(x, 3) for x in distances] if distances else None,
        "flat_srgb_endpoint_contrast": contrast, "findings": findings,
    }


def check(brief, brief_sha256, candidate_id, title, margin_mm, byline_margin_mm=None):
    brief = Path(brief)
    if (candidate_id not in ZONES or not line(title, 96)
            or type(margin_mm) not in (int, float) or not 0 < margin_mm <= 50):
        raise ValueError("provide an exact generated style, title and 0–50 mm positive margin")
    if byline_margin_mm is not None and (
        type(byline_margin_mm) not in (int, float) or not 0 < byline_margin_mm <= 50
    ):
        raise ValueError("byline needs its own positive margin up to 50 mm")
    review = evaluate(brief)
    if review["brief_sha256"] != brief_sha256 or review.get("book", {}).get("title") != title:
        raise ValueError("brief hash or intended title differs")
    candidate = next((r for r in review["candidates"] if r["id"] == candidate_id), None)
    if candidate is None or candidate["png"] != candidate_id + ".png":
        raise ValueError("generated cover candidate not found")
    data = read_regular(brief.absolute().parent / candidate["png"], 8 * 1024 * 1024)
    if sha256(data).hexdigest() != candidate["sha256"]:
        raise ValueError("candidate PNG changed")
    with Image.open(BytesIO(data), formats=("PNG",)) as image:
        if image.mode != "RGB" or image.size != (WIDTH, HEIGHT):
            raise ValueError("unsupported candidate raster; expected generated RGB cover")
        title_field = _field(image, ZONES[candidate_id], review["placement_mm"], margin_mm, "title")
        byline = (_field(image, BYLINE_ZONES[candidate_id], review["placement_mm"], byline_margin_mm, "byline")
                  if byline_margin_mm is not None else None)
    findings = list(candidate["technical_holds"]) + title_field["findings"]
    if byline is not None:
        findings += byline["findings"]
    report = {"schema": "autobookforge.registered-cover-title-proof.v1",
              "candidate_id": candidate_id, "brief_sha256": brief_sha256, "png_sha256": candidate["sha256"],
              "bound_intended_title": title, "title_ink_box_px": title_field["ink_box_px"],
              "safe_margin_mm": margin_mm,
              "edge_clearance_mm_left_top_right_bottom": title_field["edge_clearance_mm_left_top_right_bottom"],
              "flat_srgb_endpoint_contrast": title_field["flat_srgb_endpoint_contrast"], "findings": findings,
              "status": "HOLD" if findings else "MEASURED", "title_ocr_verified": False,
              "publication_approved": False}
    if byline is not None:
        report["byline"] = {"bound_intended_author": review["book"]["author"], **byline, "ocr_verified": False}
    return report

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("brief")
    parser.add_argument("--brief-sha256", required=True)
    parser.add_argument("--candidate-id", choices=ZONES, required=True)
    parser.add_argument("--title", required=True)
    parser.add_argument("--margin-mm", type=float, required=True)
    parser.add_argument("--byline-margin-mm", type=float)
    try:
        report = check(**vars(parser.parse_args()))
        print(json.dumps(report))
        return 1 if report["status"] == "HOLD" else 0
    except (OSError, ValueError, RecursionError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    raise SystemExit(main())
