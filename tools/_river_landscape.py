"""Deterministic river landscape drawn from original geometry, not reference artwork."""
from random import Random

from PIL import Image, ImageChops, ImageDraw, ImageFilter

LANDSCAPE_SIZE = (900, 420)
PAPER = (244, 239, 226)
PINES = (66, 79, 73)
# Sparse landmarks, rather than repeated or uniformly spaced peaks.
FAR = [(0, 170), (40, 162), (69, 151), (92, 149), (121, 136), (145, 144), (178, 140),
       (222, 122), (243, 100), (266, 91), (280, 101), (306, 121), (335, 123), (359, 147),
       (388, 163), (411, 166), (445, 184), (474, 186), (516, 204), (552, 216), (608, 225)]
MID = [(0, 196), (46, 194), (76, 172), (106, 149), (137, 124), (160, 112), (181, 118),
       (192, 139), (208, 139), (221, 159), (253, 184), (282, 180), (303, 193), (326, 196),
       (358, 211), (391, 213), (412, 230), (462, 238), (504, 245)]
RIGHT = [(421, 237), (464, 225), (486, 205), (512, 194), (527, 163), (547, 154),
         (564, 159), (579, 145), (598, 143), (618, 180), (644, 191), (662, 205),
         (690, 201), (714, 216), (752, 217), (784, 228), (823, 228), (899, 244)]
BANK = [(0, 319), (55, 317), (111, 313), (159, 306), (221, 302), (290, 303), (339, 295),
        (377, 288), (397, 286), (430, 267), (460, 254), (481, 249), (501, 248), (527, 256),
        (554, 253), (597, 239), (631, 222), (649, 222), (676, 203), (703, 209), (722, 192),
        (740, 190), (757, 176), (783, 182), (804, 168), (836, 166), (849, 153), (875, 160), (899, 150)]


def _round_ridge(points):
    soft = [points[0]]
    for (x, y), (u, v) in zip(points, points[1:]):
        soft.extend(((.83 * x + .17 * u, .83 * y + .17 * v), (.17 * x + .83 * u, .17 * y + .83 * v)))
    soft.append(points[-1])
    return soft


def _slope(canvas, grain, silhouette, foot, ink, fade=35):
    """Feather the foot and break up dense ink with softly structured paper grain."""
    w, h = LANDSCAPE_SIZE
    with Image.new("L", (w, h)) as shape, Image.new("L", (1, h)) as vertical:
        ImageDraw.Draw(shape).polygon(_round_ridge(silhouette) + [(silhouette[-1][0], foot), (silhouette[0][0], foot)], fill=255)
        vertical.putdata([min(255, max(0, (foot - y) * 255 // fade)) for y in range(h)])
        with shape.filter(ImageFilter.GaussianBlur(.7)) as soft, vertical.resize((w, h)) as height:
            with ImageChops.multiply(soft, height) as bottom, ImageChops.multiply(bottom, grain) as textured:
                canvas.paste(ink, (0, 0, w, h), textured)


def _pine(draw, x, y, h, angle, seed):
    r = Random(seed)
    tip = (x + angle, y - h)
    draw.line([(x, y), (x + angle * .38, y - h * .57), tip], fill=PINES, width=2 if h >= 58 else 1)
    for n in range(7):
        t = .23 + .105 * n
        bx, by = tip[0] - angle * t, tip[1] + h * t
        for side in (-1, 1):
            span = (5 + .29 * h * t) * r.uniform(.55, 1.04)
            ex, ey = bx + side * span, by + r.uniform(-.12, .08) * h
            draw.line([(bx, by), ((bx + ex) / 2, (by + ey) / 2 + 1), (ex, ey)], fill=PINES, width=1)
            for j in range(5):
                f = .46 + j * .12
                px, py = bx + (ex - bx) * f, by + (ey - by) * f
                draw.line([(px, py), (px + side * r.uniform(1, 5), py - r.uniform(1, 3.5))], fill=PINES, width=1)


def render_landscape():
    """Quiet paper, soft distant forms, clear near-bank ink and a pale river."""
    w, h = LANDSCAPE_SIZE
    r = Random(472661)
    # Low-amplitude linen/paper variation, with no scanned texture.
    with Image.new("L", (180, 84)) as flecks:
        flecks.putdata([r.randrange(201, 255) for _ in range(180 * 84)])
        with flecks.resize(LANDSCAPE_SIZE, Image.Resampling.BICUBIC) as grain:
            paper = Image.new("RGB", LANDSCAPE_SIZE, PAPER)
            wash = grain.point(lambda n: 6 + (n // 48) * 9)
            with wash:
                paper.paste((226, 222, 212), (0, 0, w, h), wash)
            _slope(paper, grain, FAR, 252, (177, 187, 181), 65)
            _slope(paper, grain, RIGHT, 271, (159, 174, 169), 50)
            _slope(paper, grain, MID, 270, (127, 147, 144), 52)
            _slope(paper, grain, BANK, 420, (88, 102, 94), 155)

    draw = ImageDraw.Draw(paper, "RGBA")
    # Sparse rock faces follow the bank's angle, not the boundaries of the canvas.
    for baseline in (
        [(630, 234), (653, 230), (676, 222), (699, 224), (720, 215)],
        [(701, 226), (728, 227), (744, 211), (770, 209), (798, 194), (839, 194), (870, 184)],
        [(744, 247), (772, 241), (799, 222), (833, 223), (884, 205)],
        [(789, 261), (825, 250), (851, 255), (890, 237)],
        [(474, 258), (509, 267), (544, 260), (578, 259)],
    ):
        draw.line(baseline, fill=(82, 91, 80, 77), width=1, joint="curve")
    for _ in range(95):
        x = r.randrange(584, 897)
        y = r.randrange(236, 294)
        length = r.randrange(2, 15)
        draw.line([(x, y), (x + length, y - r.randrange(1, 5))],
                  fill=(70, 84, 77, r.randrange(18, 70)), width=1)
    for line in (
        [(191, 281), (252, 280), (283, 279)], [(283, 275), (329, 273), (354, 270)],
        [(390, 252), (421, 251), (439, 250)], [(405, 261), (430, 260), (445, 256)],
        [(102, 299), (144, 297), (181, 297), (203, 296)], [(28, 306), (83, 305), (103, 303)],
    ):
        draw.line(line, fill=(115, 132, 127, 78), width=1)
    for x, y, ht, lean, seed in (
        (754, 186, 64, -8, 14), (766, 188, 45, 7, 27), (787, 190, 32, 2, 21),
        (815, 177, 80, -12, 16), (828, 175, 56, 8, 31), (838, 172, 45, 4, 33),
        (871, 174, 32, -3, 44), (663, 228, 31, 5, 9), (674, 220, 21, 2, 3),
    ):
        _pine(draw, x, y, ht, lean, seed)
    return paper
