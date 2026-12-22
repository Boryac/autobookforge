"""Original deterministic branch engraving for the chapter illustration generator."""
from math import hypot, pi, sin

from PIL import Image, ImageDraw

ENGRAVING_SIZE = (900, 420)
PAPER = (243, 238, 225)
INK = (97, 104, 93)
VEIN = (133, 139, 121)
ETCH = (165, 169, 150)
PALE = (203, 203, 184)
WASH = (229, 229, 213)
SCALE = 2


def _points(points):
    return [(round(x * SCALE), round(y * SCALE)) for x, y in points]


def _stroke(draw, points, color, width=0.7):
    draw.line(_points(points), fill=color, width=max(1, round(SCALE * width)), joint="curve")


def _stem(draw, start, a, b, end, width):
    def position(t):
        u = 1 - t
        return tuple(u**3 * start[i] + 3 * u * u * t * a[i] + 3 * u * t * t * b[i] + t**3 * end[i]
                     for i in range(2))
    # Individually taper ink segments toward the tips, keeping joins rounded.
    samples = [position(i / 28) for i in range(29)]
    for i, (first, last) in enumerate(zip(samples, samples[1:])):
        _stroke(draw, (first, last), INK if i < 23 else VEIN, max(.45, width * (1 - .79 * i / 27)))
    return position


def _leaf(draw, origin, tip, width, bow):
    dx, dy = tip[0] - origin[0], tip[1] - origin[1]
    length = hypot(dx, dy)
    nx, ny = -dy / length, dx / length

    def point(t, across):
        envelope = sin(pi * t) ** .84
        drift = bow * sin(pi * t) + across * width * envelope * (1.11 - .36 * t)
        return origin[0] + dx * t + nx * drift, origin[1] + dy * t + ny * drift

    ts = [n / 40 for n in range(41)]
    top = [point(t, -1) for t in ts]
    bottom = [point(t, 1) for t in reversed(ts)]
    draw.polygon(_points(top + bottom), fill=WASH)
    _stroke(draw, top + bottom + top[:1], INK, .85)
    _stroke(draw, [point(t, 0) for t in ts], VEIN, .8)
    for side in (-1, 1):
        for n in range(8):
            t = .085 + .091 * n
            tip_t = min(.98, t + .19)
            _stroke(draw, [point(t, 0), point(t + .085, side * .46), point(tip_t, side * .92)], VEIN, .54)
            # Short secondary marks evoke an engraved burin; only the shaded side is dense.
            for j in range(1, 4 if side == 1 else 3):
                offset = j * .019
                _stroke(draw, [point(t + offset + .062, side * .43),
                               point(min(.98, tip_t + offset), side * .81)], ETCH, .48)
            if side == 1 and n % 2 == 0:
                _stroke(draw, [point(t + .12, .52), point(t + .163, .73),
                               point(t + .209, .71)], PALE, .48)


def _bud(draw, root, tip, width):
    _leaf(draw, root, tip, width, 1.8)


def render_engraving():
    """RGB paper-field illustration; no text, scanned material or species identification."""
    width, height = ENGRAVING_SIZE
    with Image.new("RGB", (width * SCALE, height * SCALE), PAPER) as scaled:
        draw = ImageDraw.Draw(scaled)
        stem = _stem(draw, (267, 359), (384, 339), (468, 217), (570, 94), 3.2)
        left = _stem(draw, stem(.32), (323, 272), (281, 192), (248, 137), 2.0)
        right = _stem(draw, stem(.47), (517, 269), (599, 308), (686, 278), 2.1)
        crown = _stem(draw, stem(.72), (577, 196), (622, 148), (656, 112), 1.9)
        top = _stem(draw, stem(.87), (537, 113), (516, 77), (480, 58), 1.3)

        # Positional and profile differences are authored to keep overlapping silhouettes clear.
        for anchor, tip, breadth, bow in (
            (left(.12), (277, 273), 16, 8),
            (left(.30), (342, 182), 14, -7),
            (left(.48), (205, 200), 18, 10),
            (left(.68), (286, 110), 11, -5),
            (left(.90), (218, 115), 10, 3),
            (stem(.56), (368, 147), 21, -10),
            (stem(.64), (387, 112), 15, -7),
            (right(.30), (568, 220), 15, -8),
            (right(.49), (528, 337), 17, 6),
            (right(.64), (647, 226), 15, -8),
            (right(.78), (626, 331), 13, 7),
            (right(.94), (728, 248), 11, -6),
            (crown(.23), (604, 203), 15, 8),
            (crown(.41), (558, 132), 12, -5),
            (crown(.62), (678, 166), 14, 9),
            (crown(.78), (622, 90), 9, -4),
            (top(.53), (529, 62), 8, -5),
            (top(.82), (472, 88), 7, 3),
            (stem(.98), (585, 59), 9, -3),
        ):
            _leaf(draw, anchor, tip, breadth, bow)

        for branch, ends in ((right, ((695, 269), (699, 281), (693, 289))),
                             (crown, ((667, 101), (676, 110), (668, 117))),
                             (left, ((237, 128), (246, 125)))):
            for j, end in enumerate(ends):
                base = branch(.95 + .013 * j)
                _bud(draw, base, end, 2.3)
        return scaled.resize(ENGRAVING_SIZE, Image.Resampling.LANCZOS)
