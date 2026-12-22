"""One exact registered opaque image for a local PDF proof."""
from __future__ import annotations

from hashlib import sha256
from io import BytesIO

from catalog_registered_assets import _entry_valid
from prepare_registered_figure import load_registry, read_regular

# Bound the decoded pixels as well as the stored bytes.
_BYTES = 4 * 1024 * 1024
_PIXELS = 3_000_000
_DPI = 300


def registered_art(registry, asset_id, scope, caption):
    from PIL import Image

    folder, entries = load_registry(registry)
    item = entries.get(asset_id)
    if not _entry_valid(item) or item["human_use_scope"] != scope:
        raise ValueError("Select an exact registered asset with matching recorded use.")
    if not isinstance(caption, str) or not 0 < len(caption) <= 180 or caption != caption.strip():
        raise ValueError("An explicit authored illustration caption is required.")
    credit = item["credit"]
    if len(credit) > 180:
        raise ValueError("The exact registered credit exceeds this proof's bound.")
    raw = read_regular(folder/item["png"], _BYTES)
    evidence = read_regular(folder/item["evidence"], 1024*1024)
    if sha256(raw).hexdigest() != item["png_sha256"] or sha256(evidence).hexdigest() != item["evidence_sha256"]:
        raise ValueError("Registered artwork or evidence no longer matches.")
    try:
        with Image.open(BytesIO(raw), formats=("PNG",)) as png:
            w,h = png.size
            if (png.mode != "RGB" or not 0 < w*h <= _PIXELS or max(w,h) > 3000 or png.is_animated
                    or "transparency" in png.info or "icc_profile" in png.info or png.get_format_mimetype() == "image/apng"):
                raise ValueError("Only bounded opaque RGB PNG without an embedded color profile is supported.")
            png.verify()
        with Image.open(BytesIO(raw), formats=("PNG",)) as png:
            pixels = png.tobytes()
    except (Image.DecompressionBombError,OSError,SyntaxError) as error:
        raise ValueError("The registered PNG cannot be safely decoded.") from error
    return {"asset_id":asset_id,"png_sha256":item["png_sha256"],"evidence_sha256":item["evidence_sha256"],
            "pixel_sha256":sha256(pixels).hexdigest(),"pixel_width":w,"pixel_height":h,
            "human_recorded_scope":scope,"authored_caption":caption,"credit":credit},pixels


def image_rect(info, width, height, margin, bleed, caption_bottom, font_size):
    x,y = info["pixel_width"], info["pixel_height"]
    top = caption_bottom + 1.6*font_size
    scale = min(72/_DPI,(width-2*margin)/x,(height-margin-top)/y)
    if not 0 < scale:
        raise ValueError("The illustration cannot fit below its caption and credit.")
    left = (width - x*scale) / 2
    return (bleed+left,bleed+top,bleed+left+x*scale,bleed+top+y*scale)


def centered_plate(info, width, height, margin, bleed, font_size, leading, ascender, descender, lines):
    """Center a whole-image + below-image caption group inside the trim safe area."""
    x, y = info["pixel_width"], info["pixel_height"]
    ascent = font_size * max(1, ascender)
    caption_height = ascent + (lines - 1) * leading + font_size * max(0, -descender)
    gap = font_size * 1.6
    fit_width = width - 2 * margin
    fit_height = height - 2 * margin - caption_height - gap
    scale = min(72 / _DPI, fit_width / x, fit_height / y)
    if not 0 < scale:
        raise ValueError("The full plate and caption cannot fit inside the safe margins.")
    left = (width - x * scale) / 2
    top = (height - y * scale - gap - caption_height) / 2
    bottom = top + y * scale
    bbox = (bleed + left, bleed + top, bleed + left + x * scale, bleed + bottom)
    return bbox, bottom + gap + ascent


def verify_image(pdf, doc, page, image, rect):
    images = page.get_images()
    entries = page.get_image_info(xrefs=True)
    if len(images) != 1 or len(entries) != 1 or not entries[0]["xref"] or images[0][1]:
        raise ValueError("Expected exactly one opaque registered image with no mask.")
    entry = entries[0]
    decoded = pdf.Pixmap(doc,entry["xref"])
    if ((decoded.width,decoded.height) != (image["pixel_width"],image["pixel_height"]) or decoded.n != 3
            or decoded.alpha or sha256(decoded.samples).hexdigest() != image["pixel_sha256"]
            or any(abs(a-b) > 0.05 for a,b in zip(entry["bbox"],rect))):
        raise ValueError("Generated image pixels or placement did not round-trip.")
