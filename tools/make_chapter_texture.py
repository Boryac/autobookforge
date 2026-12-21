"""Generate a bounded original chapter illustration as a local static PNG."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from math import sin
from pathlib import Path

from PIL import Image, ImageDraw

SIZE = (900, 420)
PRESETS = ("tidal-contour", "ledger-weave")


def render_texture(preset: str) -> bytes:
    if preset not in PRESETS:
        raise ValueError("unknown texture preset")
    w, h = SIZE
    if preset == "tidal-contour":
        image = Image.new("RGB", SIZE, (240, 236, 225))
        draw = ImageDraw.Draw(image)
        for n in range(-2, 25):
            points = [(x, 18 * n + round(27 * sin(x / 148 + n * .08) + 9 * sin(x / 64 - n * .14)))
                      for x in range(-6, w + 8, 6)]
            draw.line(points, fill=(192, 188, 169) if n % 5 == 0 else (214, 207, 188),
                      width=2 if n % 5 == 0 else 1)
    else:
        image = Image.new("RGB", SIZE, (236, 237, 229))
        draw = ImageDraw.Draw(image)
        for row, y in enumerate(range(18, h, 32)):
            draw.line((0, y, w, y), fill=(180, 192, 180), width=2 if row % 4 == 0 else 1)
            for x in range(-20 + 14 * (row % 2), w, 28):
                draw.line((x, y, x, min(y + 21, h)), fill=(201, 209, 193))
                draw.line((x + 3, y + 21, x + 13, y + 21), fill=(212, 218, 204))
    out = BytesIO()
    image.save(out, format="PNG", compress_level=6)
    return out.getvalue()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("preset", choices=PRESETS)
    parser.add_argument("output", type=Path, help="new .png file; never overwrites")
    args = parser.parse_args()
    if args.output.suffix.lower() != ".png":
        parser.error("output must end in .png")
    data = render_texture(args.preset)
    try:
        with args.output.open("xb") as stream:
            stream.write(data)
    except OSError as exc:
        parser.error(str(exc))
    print(json.dumps({"preset": args.preset, "width_px": SIZE[0], "height_px": SIZE[1],
                      "sha256": sha256(data).hexdigest()}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
