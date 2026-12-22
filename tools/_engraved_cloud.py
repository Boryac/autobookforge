"""Original quiet engraved cloud cartouche; no sampled or external artwork."""
from math import cos, sin, tau

from PIL import Image, ImageDraw


def _sweep(start, *segments):
    points = [start]
    for first, second, end in segments:
        x, y = points[-1]
        for step in range(1, 31):
            t = step / 30
            u = 1 - t
            points.append((x*u**3 + 3*first[0]*u*u*t + 3*second[0]*u*t*t + end[0]*t**3,
                           y*u**3 + 3*first[1]*u*u*t + 3*second[1]*u*t*t + end[1]*t**3))
    return points


def render_cloud(size):
    mask = Image.new("L", (size[0]*2, size[1]*2))
    trace = ImageDraw.Draw(mask)

    def stroke(points, ink, weight=1):
        trace.line([(round(x*2), round(y*2)) for x, y in points], fill=ink, width=weight*2)

    crown = _sweep((302, 226), ((352, 223), (355, 183), (392, 184)),
                   ((416, 185), (406, 142), (452, 131)), ((487, 122), (481, 80), (528, 70)),
                   ((562, 61), (582, 85), (583, 105)), ((586, 121), (603, 121), (617, 118)),
                   ((646, 110), (674, 125), (681, 146)), ((692, 182), (656, 193), (637, 181)))
    stroke(crown, 225, 2)
    lower = _sweep((655, 181), ((634, 199), (603, 188), (573, 207)),
                   ((554, 220), (524, 219), (523, 201)), ((521, 185), (548, 184), (551, 198)))
    stroke(lower, 174, 2)
    stroke(_sweep((287, 244), ((334, 241), (351, 227), (380, 210)),
                  ((400, 200), (419, 200), (440, 194)), ((469, 189), (475, 161), (500, 162)),
                  ((517, 162), (522, 175), (520, 185))), 182, 2)
    stroke(_sweep((306, 252), ((369, 247), (402, 224), (452, 219)),
                  ((474, 217), (495, 218), (519, 221))), 125)
    stroke(_sweep((428, 250), ((484, 240), (549, 242), (581, 225)),
                  ((603, 213), (609, 210), (631, 208))), 103)
    stroke(_sweep((499, 261), ((544, 260), (579, 250), (610, 237)),
                  ((634, 226), (659, 231), (677, 224))), 86)

    for cx, cy, spin, radius, color in ((536, 111, -.13, 29, 187),
                                        (642, 151, .40, 22, 158),
                                        (450, 161, .26, 16, 132)):
        coil = []
        for n in range(89):
            t = n / 88
            r = radius*(1-t)**1.08
            a = tau*(1.16*t + spin)
            coil.append((cx + r*cos(a), cy + .69*r*sin(a)))
        stroke(coil, color, 2)

    # Follow the carved shoulder and fade by position rather than tile a hatch pattern.
    for i, (x, y) in enumerate(crown[13:174:5]):
        a = 28 + min(i, 28-i if i < 28 else 0)*4
        stroke([(x+1, y+4), (x-7-i%3, y+11+i%4)], a)
    for i, (x, y) in enumerate(lower[16:109:7]):
        stroke([(x+3, y+6), (x-5, y+13+i%3)], 45)
    for x, y, length in ((365, 270, 24), (400, 268, 13), (593, 263, 19), (635, 250, 16)):
        stroke([(x, y), (x+length, y-2)], 62)

    image = Image.new("RGBA", size, (112, 108, 101, 0))
    with mask, mask.resize(size, Image.Resampling.LANCZOS) as alpha:
        image.putalpha(alpha)
    return image
