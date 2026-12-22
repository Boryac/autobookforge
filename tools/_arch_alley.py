"""A separate, original foreground-arch composition of the lamplit alley scene."""
from math import cos, pi, sin
from random import Random

from PIL import Image, ImageDraw

from _lamplit_alley import ALLEY_SIZE, render_alley

ARCH_CREDIT = "AutoBookForge 原创拱门夜巷版刻"


def render_arch_alley():
    im = render_alley()
    p = ImageDraw.Draw(im)
    rng = Random(62047)
    # Receding silhouettes interleave; midground wall edges meet the old central road.
    for shape, tone, ridge, edge in (
        ([(380, 295), (390, 247), (418, 250), (429, 264), (429, 314), (406, 323)],
         (47, 59, 61), [(390, 247), (418, 250), (433, 265)], (77, 84, 74)),
        ([(522, 306), (528, 268), (553, 250), (580, 255), (591, 304), (564, 323)],
         (42, 52, 55), [(526, 267), (550, 249), (581, 255)], (67, 77, 73)),
        ([(419, 311), (435, 278), (456, 277), (462, 286), (464, 311), (446, 318)],
         (54, 65, 62), [(434, 278), (456, 277), (465, 287)], (79, 85, 76)),
    ):
        p.polygon(shape, fill=tone)
        p.line(ridge, fill=edge, width=2)
    for x, y in ((398, 267), (410, 269), (541, 272), (560, 267), (443, 289), (450, 289)):
        p.rectangle((x, y, x+3, y+7), fill=(158, 112, 67))
    for i in range(95):
        y = rng.randrange(308, 479)
        f = (y-308)/171
        # Interrupted grazing light widens with perspective instead of a solid painted stripe.
        x = int(458 + 57*f + rng.uniform(-1, 1)*(11+105*f))
        p.line([(x, y), (x+rng.randrange(2,6+int(15*f)), y)],
               fill=rng.choice(((122, 108, 77), (145, 121, 83), (157, 133, 89), (105, 101, 79))),
               width=1+int(f>.7))
    # The uneven stone aperture shows the far moon intact; no external masks or textures.
    w, h = ALLEY_SIZE
    cx, cy, rx, ry = 476, 239, 400, 224
    def point(n, inset=0):
        t = pi*n
        return (round(cx+(rx-inset)*cos(t)), round(cy-(ry-inset)*sin(t)))
    with Image.new("L", ALLEY_SIZE, 255) as mask, Image.new("RGB", ALLEY_SIZE, (25, 31, 34)) as stone:
        m = ImageDraw.Draw(mask)
        m.polygon([(76, h), *[point(1-i/200) for i in range(201)], (876, h)], fill=0)
        s = ImageDraw.Draw(stone)
        for i in range(400):
            y = rng.randrange(h)
            x = rng.randrange(w)
            tone = rng.choice(((35, 42, 44), (46, 50, 48), (31, 39, 41), (53, 55, 48)))
            if y < 185:
                x = rng.randrange(w)
            else:
                x = rng.choice((rng.randrange(96), rng.randrange(856, w)))
            s.line([(x, y), (x+rng.randrange(2, 14), y+rng.randrange(-3, 2))], fill=tone)
        im.paste(stone, (0, 0), mask)
    for lo, hi, tone in ((.0, .29, (88, 80, 65)), (.35, .62, (100, 87, 69)),
                         (.65, 1., (72, 71, 61))):
        p.line([point(lo+(hi-lo)*i/60) for i in range(61)], fill=tone, width=2)
    for k in range(1, 17):
        a = k/17
        x, y = point(a)
        dx, dy = x-cx, y-cy
        mag = max(abs(dx), abs(dy))
        reach = rng.randrange(13, 29)
        p.line([(x, y), (round(x+dx/mag*reach), round(y+dy/mag*reach))], fill=(84, 75, 61), width=2)
    p.line([(76, 240), (76, 287), (80, 310), (77, 396), (84, 477)], fill=(79, 73, 60), width=2)
    p.line([(875, 239), (877, 329), (871, 410), (873, 479)], fill=(75, 69, 58), width=2)

    # Small near figure breaks the symmetry without purporting to be a real person.
    p.polygon([(285, 387), (345, 401), (311, 412), (266, 405)], fill=(39, 47, 46))
    p.ellipse((262, 308, 280, 333), fill=(27, 34, 37))
    p.polygon([(268, 328), (281, 329), (287, 350), (288, 375), (281, 378),
               (280, 395), (274, 395), (271, 379), (264, 397), (257, 397), (260, 373),
               (254, 369), (255, 344)], fill=(27, 34, 37))
    p.line([(279, 335), (285, 350), (285, 369)], fill=(98, 91, 72), width=2)
    p.rectangle((0, 0, w-1, h-1), outline=(116, 106, 85), width=2)
    return im
