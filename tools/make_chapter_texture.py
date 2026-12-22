"""Generate a bounded original chapter illustration as a local static PNG."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
import re
from math import cos, sin
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

from _botanical_engraving import ENGRAVING_SIZE, render_engraving
from _dusk_accent import DUSK_CREDIT, render_dusk
from _lamplit_alley import ALLEY_CREDIT, ALLEY_SIZE, render_alley
from _arch_alley import ARCH_CREDIT, render_arch_alley
from _violet_bloom import BLOOM_CREDIT, BLOOM_SIZE, render_bloom
from _maritime_plate import MARITIME_CREDIT, MARITIME_SIZE, render_maritime
from _spectral_aperture import SPECTRAL_CREDIT, SPECTRAL_SIZE, render_spectral
from _fox_story import FOX_CREDIT, FOX_SIZE, render_fox
from _folding_plate import FOLD_CREDIT, FOLD_SIZE, render_folding_plate
from _engraved_cloud import render_cloud
from _deco_fan import render_deco
from _river_landscape import LANDSCAPE_SIZE, render_landscape
from _signal_geometry import SIGNAL_CREDIT, SIGNAL_SIZE, render_signal_geometry
from _stone_arch_engraving import STONE_ARCH_CREDIT, STONE_ARCH_SIZE, render_stone_arch

SIZE = (900, 420)
PRESET_SIZES = {"tidal-contour": SIZE, "ledger-weave": SIZE,
                "moon-gate": (900, 360), "field-specimen": (900, 480),
                "botanical-engraving": ENGRAVING_SIZE, "river-mist-landscape": LANDSCAPE_SIZE,
                "signal-geometry": SIGNAL_SIZE, "stone-arch-engraving": STONE_ARCH_SIZE,
                "lamplit-alley": ALLEY_SIZE, "alley-through-arch": ALLEY_SIZE,
                "violet-bloom-study": BLOOM_SIZE, "maritime-contour-plate": MARITIME_SIZE,
                "spectral-aperture-plate": SPECTRAL_SIZE,
                "fox-meadow-lantern": FOX_SIZE, "fox-lantern-creek": FOX_SIZE,
                "folded-note-plate": FOLD_SIZE}
PRESETS = tuple(PRESET_SIZES)


BACKGROUND_SIZE = (720, 360)
BACKGROUND_PRESETS = ("linen-swatch", "ink-edge", "dusk-flight", "engraved-cloud", "deco-fan")
BACKGROUND_CREDIT = "AutoBookForge 程序纹样"


def _background_texture(preset):
    """Original transparent monochrome strokes, confined to an inset right-hand swatch."""
    if preset == "dusk-flight":
        return render_dusk(BACKGROUND_SIZE)
    if preset == "engraved-cloud":
        return render_cloud(BACKGROUND_SIZE)
    if preset == "deco-fan":
        return render_deco(BACKGROUND_SIZE)
    mask = Image.new("L", BACKGROUND_SIZE)
    draw = ImageDraw.Draw(mask)
    if preset == "linen-swatch":
        # Interrupted ribbon ends avoid a hard card edge or a dense full-page grid.
        for n, y in enumerate(range(73, 285, 8)):
            for x in range(296 + (n % 3) * 8, 696, 24):
                taper = min(1, (x - 266) / 82, (727 - x) / 72, (296 - y) / 48, (y - 49) / 48)
                draw.line((x, y, x + 12, y + 2), fill=round(215 * taper), width=3)
        for n, x in enumerate(range(309, 695, 8)):
            for y in range(75 + (n % 2) * 8, 273, 16):
                taper = min(1, (x - 263) / 84, (721 - x) / 71, (291 - y) / 50, (y - 53) / 50)
                draw.line((x, y, x - 1, y + 8), fill=round(175 * taper), width=3)
    else:
        # Three transparent, feathered contour bands recall ink wash without using scanned art.
        for n, (offset, strength) in enumerate(((0, 63), (27, 116), (57, 183))):
            top, bottom = [], []
            for x in range(235 + n * 39, 720, 4):
                lift = 44 * sin(x / 85 + n * 0.48) + 17 * sin(x / 31 + n * 0.37)
                center = 207 - offset + lift + 0.10 * (720 - x)
                half = max(1, 42 * sin((x - 230 - n * 36) / 510 * 1.56) + 5 * cos(x / 19))
                top.append((x, round(center - half)))
                bottom.append((x, round(center + half)))
            draw.polygon(top + bottom[::-1], fill=strength)
        with mask:
            mask = mask.filter(ImageFilter.GaussianBlur(7))
    image = Image.new("RGBA", BACKGROUND_SIZE, (125, 124, 120, 0))
    with mask:
        image.putalpha(mask)
    return image


def render_texture(preset: str) -> bytes:
    if preset not in PRESETS and preset not in BACKGROUND_PRESETS:
        raise ValueError("unknown texture preset")
    size = PRESET_SIZES.get(preset, BACKGROUND_SIZE)
    w, h = size
    if preset in BACKGROUND_PRESETS:
        image = _background_texture(preset)
    elif preset == "botanical-engraving":
        image = render_engraving()
    elif preset == "river-mist-landscape":
        image = render_landscape()
    elif preset == "signal-geometry":
        image = render_signal_geometry()
    elif preset == "folded-note-plate":
        image = render_folding_plate()
    elif preset in ("fox-meadow-lantern", "fox-lantern-creek"):
        image = render_fox(preset)
    elif preset == "spectral-aperture-plate":
        image = render_spectral()
    elif preset == "maritime-contour-plate":
        image = render_maritime()
    elif preset == "violet-bloom-study":
        image = render_bloom()
    elif preset == "alley-through-arch":
        image = render_arch_alley()
    elif preset == "lamplit-alley":
        image = render_alley()
    elif preset == "stone-arch-engraving":
        image = render_stone_arch()
    elif preset == "tidal-contour":
        image = Image.new("RGB", SIZE, (240, 236, 225))
        draw = ImageDraw.Draw(image)
        for n in range(-2, 25):
            points = [(x, 18 * n + round(27 * sin(x / 148 + n * .08) + 9 * sin(x / 64 - n * .14)))
                      for x in range(-6, w + 8, 6)]
            draw.line(points, fill=(192, 188, 169) if n % 5 == 0 else (214, 207, 188),
                      width=2 if n % 5 == 0 else 1)
    elif preset == "ledger-weave":
        image = Image.new("RGB", SIZE, (236, 237, 229))
        draw = ImageDraw.Draw(image)
        for row, y in enumerate(range(18, h, 32)):
            draw.line((0, y, w, y), fill=(180, 192, 180), width=2 if row % 4 == 0 else 1)
            for x in range(-20 + 14 * (row % 2), w, 28):
                draw.line((x, y, x, min(y + 21, h)), fill=(201, 209, 193))
                draw.line((x + 3, y + 21, x + 13, y + 21), fill=(212, 218, 204))
    else:
        paper, shadow, ash, wash = (242, 238, 226), (188, 184, 167), (208, 203, 185), (228, 223, 206)
        image = Image.new("RGB", size, paper)
        draw = ImageDraw.Draw(image)
        if preset == "moon-gate":
            # An off-centre architectural ring, deliberately incomplete at the base.
            draw.arc((109, 38, 359, 288), 176, 49, fill=shadow, width=13)
            draw.arc((132, 60, 336, 264), 174, 48, fill=ash, width=4)
            draw.arc((100, 28, 368, 296), 192, 26, fill=wash, width=3)
            draw.line((79, 276, 442, 276), fill=ash, width=3)
            draw.line((110, 292, 371, 292), fill=wash, width=2)
            draw.line((363, 260, 537, 260), fill=wash, width=2)
            draw.ellipse((448, 92, 472, 116), fill=ash)
        else:
            # A stylised folded specimen, not a species illustration or a measured diagram.
            vein = [(268, 374), (333, 295), (403, 221), (465, 143), (514, 89)]
            upper = [(268, 374), (260, 297), (295, 226), (361, 179), (430, 142), (514, 89)]
            lower = [(514, 89), (499, 179), (470, 247), (418, 306), (344, 344), (268, 374)]
            draw.polygon(upper + lower[1:], fill=wash, outline=shadow, width=4)
            draw.line(vein, fill=shadow, width=5, joint="curve")
            for points in (
                ((293, 343), (296, 276), (322, 225)), ((333, 295), (344, 232), (385, 168)),
                ((378, 247), (414, 189), (450, 128)), ((333, 295), (397, 288), (455, 253)),
                ((404, 219), (456, 211), (481, 196)),
            ):
                draw.line(points, fill=ash, width=3, joint="curve")
            draw.line((586, 117, 586, 372), fill=ash, width=2)
            for y, length in ((120, 68), (161, 34), (202, 54), (243, 34), (284, 54), (325, 34), (366, 68)):
                draw.line((598, y, 598 + length, y), fill=shadow if length == 68 else wash, width=3)
            draw.line((192, 397, 665, 397), fill=ash, width=2)
    out = BytesIO()
    with image:
        image.save(out, format="PNG", compress_level=6)
    return out.getvalue()


def write_texture(preset, output, *, chapter=None, anchor=None, chapter_title=None, alt=None, caption=None):
    """Write a new PNG and, if requested, an adjacent inline-figure manifest."""
    output = Path(output)
    if output.suffix.lower() != ".png":
        raise ValueError("output must end in .png")
    if preset in BACKGROUND_PRESETS and any(value is not None for value in (chapter, anchor, chapter_title, alt, caption)):
        raise ValueError("background presets use the chapter-watermark manifest, not inline figure options")
    data = render_texture(preset)
    digest = sha256(data).hexdigest()
    manifest_path = None
    if any(value is not None for value in (chapter, anchor, chapter_title, alt, caption)):
        if type(chapter) is not int or chapter < 0:
            raise ValueError("chapter must be a zero-based nonnegative integer")
        if (anchor is None) == (chapter_title is None):
            raise ValueError("choose exactly one of anchor or chapter title")
        placement = anchor if anchor is not None else chapter_title
        if not isinstance(placement, str) or placement != placement.strip():
            raise ValueError("the selected paragraph or title must not have surrounding whitespace")
        for label, value, cap in (("placement", placement, 16384 if anchor is not None else 512),
                                  ("alt", alt, 512), ("caption", caption, 512)):
            if not isinstance(value, str) or not value.strip() or len(value) > cap or any(
                not (" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000") for c in value
            ):
                raise ValueError(f"{label} must be nonempty, single-line text within its size limit")
        if not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9._-]{0,79}\.[pP][nN][gG]", output.name):
            raise ValueError("manifest mode requires an ASCII PNG filename")
        manifest_path = output.with_suffix(".json")
        fields = dict(chapter_index=chapter)
        if anchor is not None:
            fields["after_paragraph"] = anchor
        else:
            fields.update(placement="chapter_opener", chapter_title=chapter_title)
        fields.update(png=output.name, sha256=digest, alt=alt, caption=caption)
        payload = (json.dumps(fields, ensure_ascii=False, indent=2) + "\n").encode("utf-8")
        if len(payload) > 16384:
            raise ValueError("manifest exceeds 16 KiB")
        if manifest_path.exists() or manifest_path.is_symlink():
            raise FileExistsError(manifest_path)
    with output.open("xb") as stream:
        stream.write(data)
    if manifest_path is not None:
        with manifest_path.open("xb") as stream:
            stream.write(payload)
    return digest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("preset", choices=PRESETS + BACKGROUND_PRESETS)
    parser.add_argument("output", type=Path, help="new .png file; never overwrites")
    parser.add_argument("--chapter", type=int, help="zero-based chapter number")
    location = parser.add_mutually_exclusive_group()
    location.add_argument("--anchor", help="exact paragraph before the illustration")
    location.add_argument("--chapter-title", help="exact rendered title for an opener before the prose")
    parser.add_argument("--alt", help="author-supplied alternative text")
    parser.add_argument("--caption", help="author-supplied caption")
    args = parser.parse_args()
    try:
        digest = write_texture(args.preset, args.output, chapter=args.chapter,
                               anchor=args.anchor, chapter_title=args.chapter_title,
                               alt=args.alt, caption=args.caption)
    except (OSError, ValueError) as exc:
        parser.error(str(exc))
    width, height = PRESET_SIZES.get(args.preset, BACKGROUND_SIZE)
    report = {"preset": args.preset, "width_px": width, "height_px": height, "sha256": digest}
    if args.preset in BACKGROUND_PRESETS:
        report.update(source="local-procedural-original",
                      credit=DUSK_CREDIT if args.preset == "dusk-flight" else BACKGROUND_CREDIT)
    if args.preset == "botanical-engraving":
        report.update(source="local-procedural-original", credit="AutoBookForge 程序植物版画")
    if args.preset == "river-mist-landscape":
        report.update(source="local-procedural-original", credit="AutoBookForge 程序山水")
    if args.preset == "signal-geometry":
        report.update(source="local-procedural-original", credit=SIGNAL_CREDIT)
    if args.preset == "folded-note-plate":
        report.update(source="local-procedural-original", credit=FOLD_CREDIT)
    if args.preset in ("fox-meadow-lantern", "fox-lantern-creek"):
        report.update(source="local-procedural-original", credit=FOX_CREDIT)
    if args.preset == "spectral-aperture-plate":
        report.update(source="local-procedural-original", credit=SPECTRAL_CREDIT)
    if args.preset == "maritime-contour-plate":
        report.update(source="local-procedural-original", credit=MARITIME_CREDIT)
    if args.preset == "violet-bloom-study":
        report.update(source="local-procedural-original", credit=BLOOM_CREDIT)
    if args.preset == "alley-through-arch":
        report.update(source="local-procedural-original", credit=ARCH_CREDIT)
    if args.preset == "lamplit-alley":
        report.update(source="local-procedural-original", credit=ALLEY_CREDIT)
    if args.preset == "stone-arch-engraving":
        report.update(source="local-procedural-original", credit=STONE_ARCH_CREDIT)
    print(json.dumps(report))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
