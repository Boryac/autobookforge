"""Render local cover candidates from one exact human-recorded artwork."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, __version__ as PILLOW_VERSION

from autobookforge.cover.editorial import INK, PAPER, RULE, SUB, _paint
from autobookforge.cover.generator import load_font
from catalog_registered_assets import EVIDENCE_BYTES, PNG_BYTES, _Budget, _entry_valid, _inspect_png
from check_asset_print_quality import _mm
from check_publisher_asset import unique_fields
from prepare_asset_derivatives import _fit_size
from prepare_registered_figure import KEY, leaf, line, load_registry, read_regular

WIDTH, HEIGHT = 960, 1536
PANEL_H = 450
DARK = (44, 56, 53)
LIGHT = (247, 242, 231)
MATTE = (226, 221, 207)


def _json(data):
    return (json.dumps(data, ensure_ascii=False, indent=2) + "\n").encode("utf8")


def _fit_art(canvas, art, rect):
    x, y, w, h = rect
    with art.resize((w, h), Image.Resampling.LANCZOS) as fitted, fitted.getchannel("A") as alpha:
        canvas.paste(fitted, (x, y), alpha)


def _cover(art, crop, title, author, style):
    with Image.new("RGB", (WIDTH, HEIGHT), DARK if style == "full-width-panel" else PAPER) as canvas:
        draw = ImageDraw.Draw(canvas)
        def text(value, region, high, low, *, center, kind, ink, lines):
            _paint(draw, load_font, value, region=region, start_size=high, min_size=low, centered=center,
                   kind=kind, fill=ink, max_lines=lines)

        if style == "contained-plate":
            text(title, (104, 130, 752, 278), 111, 43, center=True, kind="serif", ink=INK, lines=3)
            draw.line((405, 430, 555, 430), fill=RULE, width=2)
            w, h = _fit_size(*art.size, 728, 518)
            rect = [(WIDTH - w) // 2, 510 + (518 - h) // 2, w, h]
            x, y, _, _ = rect
            draw.rectangle((x-8, y-8, x+w+7, y+h+7), fill=MATTE, outline=RULE, width=2)
            _fit_art(canvas, art, rect)
            text(author, (118, 1160, 724, 150), 46, 25, center=True, kind="regular", ink=SUB, lines=2)
            draw.line((322, 1354, 638, 1354), fill=RULE, width=2)
        elif style == "gallery-colophon":
            w, h = _fit_size(*art.size, 820, 920)
            rect = [(WIDTH - w) // 2, 90 + (920 - h) // 2, w, h]
            x, y, _, _ = rect
            draw.rectangle((x-8, y-8, x+w+7, y+h+7), fill=MATTE, outline=RULE, width=1)
            _fit_art(canvas, art, rect)
            text(title, (84, 1054, 792, 202), 108, 40, center=False, kind="serif", ink=INK, lines=3)
            draw.line((84, 1312, 369, 1312), fill=RULE, width=2)
            text(author, (84, 1354, 792, 90), 46, 23, center=False, kind="regular", ink=SUB, lines=2)
        else:
            canvas.paste(MATTE, (0, 0, WIDTH, PANEL_H))
            rect = [0, 0, WIDTH, PANEL_H]
            with art.crop(tuple(crop)) as panel:
                _fit_art(canvas, panel, rect)
            with canvas.crop((0, 0, WIDTH, PANEL_H)) as placed, Image.new('RGB', placed.size, MATTE) as matte:
                with ImageChops.difference(placed, matte) as contribution:
                    if contribution.getbbox() is None:
                        raise ValueError("The selected panel crop contributes no visible artwork over the cover matte.")
            draw.line((0, PANEL_H, WIDTH, PANEL_H), fill=RULE, width=3)
            draw.line((111, 584, 260, 584), fill=RULE, width=3)
            text(title, (110, 650, 738, 402), 132, 51, center=False, kind="serif", ink=LIGHT, lines=4)
            text(author, (116, 1190, 726, 145), 52, 29, center=False, kind="regular", ink=LIGHT, lines=2)
        with BytesIO() as stream:
            canvas.save(stream, format="PNG", compress_level=6)
            return stream.getvalue(), rect


def prepare(registry, selection, output, *, include_gallery_colophon=False):
    folder, entries = load_registry(registry)
    if (not leaf(selection) or not selection.lower().endswith(".json")
            or not isinstance(output, str) or not KEY.fullmatch(output)):
        raise ValueError("choose an adjacent selection JSON and a new output directory name")
    destination = folder / output
    if destination.exists() or destination.is_symlink():
        raise FileExistsError(destination)
    raw = read_regular(folder / selection, 16 * 1024)
    spec = json.loads(raw.decode("utf8"), object_pairs_hook=unique_fields)
    if (not isinstance(spec, dict) or set(spec) != {"schema", "asset_id", "scope", "source_sha256", "evidence_sha256",
            "title", "author", "panel_crop", "width_mm", "height_mm", "target_ppi"}
            or spec["schema"] != "autobookforge.registered-cover-pair.v1"
            or not isinstance(spec["asset_id"], str) or not KEY.fullmatch(spec["asset_id"])
            or not line(spec["title"], 96) or not line(spec["author"], 64) or not line(spec["scope"], 512)):
        raise ValueError("select an exact registry asset and explicit title, author, use, crop and proof size")
    _mm(spec["width_mm"])
    _mm(spec["height_mm"])
    if type(spec["target_ppi"]) is not int or not 1 <= spec["target_ppi"] <= 2400:
        raise ValueError("invalid intended PPI")
    entry = entries.get(spec["asset_id"])
    if not _entry_valid(entry) or (spec["source_sha256"], spec["evidence_sha256"]) != (
            entry["png_sha256"], entry["evidence_sha256"]):
        raise ValueError("selection does not match exact registry artwork and evidence pins")
    if spec["scope"] != entry["human_use_scope"]:
        raise ValueError("selected scope differs from the human record")
    budget = _Budget()
    budget.pixels = 8_000_000
    source = budget.read(folder / entry["png"], PNG_BYTES)
    evidence = budget.read(folder / entry["evidence"], EVIDENCE_BYTES)
    if sha256(source).hexdigest() != spec["source_sha256"] or sha256(evidence).hexdigest() != spec["evidence_sha256"]:
        raise ValueError("local source or evidence digest mismatch")
    issue, size = _inspect_png(source, budget)
    if issue is not None:
        raise ValueError(issue)
    crop = spec["panel_crop"]
    if not isinstance(crop, list) or len(crop) != 4 or any(type(n) is not int for n in crop):
        raise ValueError("panel crop needs four integer coordinates")
    x0, y0, x1, y1 = crop
    if (not (0 <= x0 < x1 <= size[0] and 0 <= y0 < y1 <= size[1])
            or (x1-x0)*PANEL_H != (y1-y0)*WIDTH or x1-x0 < WIDTH//2):
        raise ValueError("panel crop must be a 32:15 in-bounds rectangle at least 480 px wide")
    label = entry["source_label"]
    prepared, candidates = {}, []
    with Image.open(BytesIO(source), formats=("PNG",)) as picture:
        if picture.getexif().get(274, 1) != 1:
            raise ValueError("source is not upright; explicitly pin an upright derivative")
        with picture.convert("RGBA") as art:
            styles = ("contained-plate", "full-width-panel")
            if include_gallery_colophon:
                styles += ("gallery-colophon",)
            for style in styles:
                data, rect = _cover(art, crop, spec["title"], spec["author"], style)
                if len(data) > PNG_BYTES:
                    raise ValueError("cover candidate exceeds 8 MiB")
                filename = style + ".png"
                prepared[filename] = data
                candidates.append({
                    "id": style, "png": filename, "sha256": sha256(data).hexdigest(), "source_label": label,
                    "source_crop": crop if style == "full-width-panel" else [0, 0, *size], "art_rect": rect,
                })
    brief = _json({
        "schema": "autobookforge.cover-candidates.v1", "intended_use": spec["scope"], "width_mm": spec["width_mm"],
        "height_mm": spec["height_mm"], "target_ppi": spec["target_ppi"],
        "book": {"title": spec["title"], "author": spec["author"]},
        "candidates": [{key: row[key] for key in ("id", "png", "sha256", "source_label")} for row in candidates],
    })
    report = {
        "schema": "autobookforge.registered-cover-pair-receipt.v1", "selection_sha256": sha256(raw).hexdigest(),
        "brief_sha256": sha256(brief).hexdigest(), "asset_id": spec["asset_id"], "scope": spec["scope"],
        "source_sha256": spec["source_sha256"], "evidence_sha256": spec["evidence_sha256"],
        "credit": entry["credit"], "title": spec["title"], "author": spec["author"], "source_pixels": size,
        "candidate_pixels": [WIDTH, HEIGHT], "renderer": "Pillow " + PILLOW_VERSION, "candidates": candidates,
        "publication_approved": False,
    }
    destination.mkdir()
    for name, data in {**prepared, "receipt.json": _json(report), "brief.json": brief}.items():
        with (destination / name).open("xb") as stream:
            stream.write(data)
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("registry")
    parser.add_argument("selection", help="adjacent selection JSON filename")
    parser.add_argument("output", help="new adjacent output directory")
    parser.add_argument("--include-gallery-colophon", action="store_true",
                        help="add an artwork-first third candidate without changing the default pair")
    try:
        print(json.dumps(prepare(**vars(parser.parse_args()))))
    except (OSError, ValueError, RecursionError) as exc:
        parser.error(str(exc))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
