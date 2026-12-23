"""Proof 2–8 explicitly selected local illustrations on one non-destructive contact sheet."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont, __version__ as PILLOW_VERSION

from catalog_registered_assets import EVIDENCE_BYTES, PNG_BYTES, _Budget, _entry_valid, _open_verified_png
from check_publisher_asset import unique_fields
from prepare_asset_derivatives import _fit_size
from prepare_registered_figure import DIGEST, KEY, leaf, line, load_registry, read_regular

WIDTH, MARGIN, TOP, ROW_HEIGHT = 880, 24, 94, 324
GAP, PANEL_WIDTH, IMAGE_HEIGHT = 16, 408, 196
PAPER, CARD, MATTE, INK, RULE = "#f1eee8", "#fbfaf8", "#e4e0d9", "#202321", "#938c82"


def _card(canvas, draw, fonts, index, folder, entry, choice, budget):
    asset, filename = choice["asset_id"], entry["png"]
    png = budget.read(folder / filename, PNG_BYTES)
    if sha256(png).hexdigest() != choice["png_sha256"]:
        raise ValueError(f"{asset}: PNG digest mismatch")
    issue, size, decoded = _open_verified_png(png, budget)
    if issue is not None:
        raise ValueError(f"{asset}: {issue}")
    try:
        evidence = budget.read(folder / entry["evidence"], EVIDENCE_BYTES)
        if sha256(evidence).hexdigest() != entry["evidence_sha256"]:
            raise ValueError(f"{asset}: separate evidence digest mismatch")
        return _draw_card(canvas, draw, fonts, index, entry, choice, size, decoded)
    finally:
        decoded.close()


def _draw_card(canvas, draw, fonts, index, entry, choice, size, decoded):
    asset, filename = choice["asset_id"], entry["png"]
    x = MARGIN + (index % 2) * (PANEL_WIDTH + GAP)
    y = TOP + (index // 2) * ROW_HEIGHT
    draw.rounded_rectangle((x, y, x + PANEL_WIDTH - 1, y + ROW_HEIGHT - GAP), radius=8, fill=CARD)
    image_font, text_font = fonts
    heading = f"{index+1:02d} / {asset}"
    if draw.textlength(heading, font=image_font) > PANEL_WIDTH - 24:
        while draw.textlength(heading + "...", font=image_font) > PANEL_WIDTH - 24:
            heading = heading[:-1]
        heading += "..."
    draw.text((x + 12, y + 12), heading, fill=INK, font=image_font)
    view_x, view_y, view_w = x + 12, y + 38, PANEL_WIDTH - 24
    draw.rectangle((view_x, view_y, view_x + view_w - 1, view_y + IMAGE_HEIGHT - 1), fill=MATTE)
    w, h = _fit_size(*size, view_w - 12, IMAGE_HEIGHT - 12)
    left, top = view_x + (view_w - w) // 2, view_y + (IMAGE_HEIGHT - h) // 2
    if decoded.getexif().get(274, 1) != 1:
        raise ValueError(f"{asset}: use a pinned upright derivative")
    with decoded.convert("RGBA") as rgba, rgba.resize((w, h), Image.Resampling.LANCZOS) as preview:
        with preview.getchannel("A") as alpha:
            canvas.paste(preview, (left, top), alpha)
    draw.rectangle((left - 1, top - 1, left + w, top + h), outline=RULE)
    rest, row = filename, 0
    while rest:
        end = len(rest)
        while draw.textlength(rest[:end], font=text_font) > view_w:
            end -= 1
        if row >= 3:
            raise ValueError(f"{asset}: filename exceeds the proof label space")
        draw.text((x + 12, y + 239 + 14 * row), rest[:end], fill=INK, font=text_font)
        rest, row = rest[end:], row + 1
    draw.text((x + 12, y + 284), f"{size[0]} x {size[1]} px  /  SHA-256 {choice['png_sha256'][:12]}...",
              fill=INK, font=text_font)
    return {
        "asset_id": asset, "filename": filename, "source_label": entry["source_label"], "credit": entry["credit"],
        "source_sha256": choice["png_sha256"], "evidence_sha256": entry["evidence_sha256"],
        "source_pixels": size, "source_crop_xyxy_exclusive": [0, 0, *size],
        "proof_image_rect_xywh": [left, top, w, h], "recorded_scope": entry["human_use_scope"],
    }


def render_sheet(folder, entries, raw, *, title="Illustration contact sheet"):
    spec = json.loads(raw.decode("utf8"), object_pairs_hook=unique_fields)
    if (not isinstance(spec, dict) or set(spec) != {"schema", "scope", "assets"}
            or spec["schema"] != "autobookforge.asset-contact-sheet-selection.v1"
            or not line(spec["scope"], 512) or not isinstance(spec["assets"], list) or not 2 <= len(spec["assets"]) <= 8):
        raise ValueError("choose 2–8 registered PNGs and their exact recorded use")

    seen, picks = set(), []
    for choice in spec["assets"]:
        if (not isinstance(choice, dict) or set(choice) != {"asset_id", "png_sha256"}
                or not isinstance(choice["asset_id"], str) or not KEY.fullmatch(choice["asset_id"])
                or choice["asset_id"] in seen or not isinstance(choice["png_sha256"], str)
                or not DIGEST.fullmatch(choice["png_sha256"])):
            raise ValueError("select distinct asset IDs and their exact PNG digests")
        key = choice["asset_id"]
        entry = entries.get(key)
        if not _entry_valid(entry) or entry["png_sha256"] != choice["png_sha256"]:
            raise ValueError(f"{key}: invalid registry entry or stale selection")
        if entry["human_use_scope"] != spec["scope"]:
            raise ValueError(f"{key}: requested use differs from the human record")
        picks.append((entry, choice))
        seen.add(key)

    height = TOP + ROW_HEIGHT * ((len(picks) + 1) // 2) + 12
    budget = _Budget()
    with Image.new("RGB", (WIDTH, height), PAPER) as canvas:
        draw = ImageDraw.Draw(canvas)
        draw.text((MARGIN, 18), title, fill=INK, font=ImageFont.load_default(size=26))
        draw.text((MARGIN, 56), "Whole frame / no crop / visual review only", fill=INK,
                  font=ImageFont.load_default(size=15))
        draw.line((MARGIN, 79, WIDTH - MARGIN, 79), fill=RULE)
        fonts = (ImageFont.load_default(size=12), ImageFont.load_default(size=11))
        records = [_card(canvas, draw, fonts, index, folder, entry, choice, budget)
                   for index, (entry, choice) in enumerate(picks)]
        with BytesIO() as buffer:
            canvas.save(buffer, format="PNG", compress_level=6)
            sheet = buffer.getvalue()
    receipt = {
        "schema": "autobookforge.asset-contact-sheet-receipt.v1", "selection_sha256": sha256(raw).hexdigest(),
        "sheet": "contact-sheet.png", "sheet_sha256": sha256(sheet).hexdigest(), "canvas_pixels": [WIDTH, height],
        "renderer": "Pillow " + PILLOW_VERSION, "scope": spec["scope"], "assets": records,
        "color_managed_print_proof": False, "publication_approved": False,
    }
    return sheet, receipt


def prepare(registry, selection, output):
    folder, entries = load_registry(registry)
    if (not leaf(selection) or not selection.lower().endswith(".json")
            or not isinstance(output, str) or not KEY.fullmatch(output)):
        raise ValueError("choose an adjacent selection JSON and a fresh output directory name")
    destination = folder / output
    if destination.exists() or destination.is_symlink():
        raise FileExistsError(destination)
    raw = read_regular(folder / selection, 16 * 1024)
    sheet, receipt = render_sheet(folder, entries, raw)
    destination.mkdir()
    with (destination / receipt["sheet"]).open("xb") as stream:
        stream.write(sheet)
    with (destination / "receipt.json").open("xb") as stream:
        stream.write((json.dumps(receipt, ensure_ascii=False, indent=2) + "\n").encode("utf8"))
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("registry")
    parser.add_argument("selection", help="adjacent selection JSON filename")
    parser.add_argument("output", help="fresh adjacent directory name")
    try:
        print(json.dumps(prepare(**vars(parser.parse_args()))))
    except (OSError, ValueError, RecursionError) as exc:
        parser.error(str(exc))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
