"""Small original dusk accent; an alpha mask on transparent ink, not a full background."""
from PIL import Image, ImageDraw

DUSK_CREDIT = "AutoBookForge 程序暮色纹样"
SCALE = 2


def _curve(a, b, c, d):
    points = []
    for index in range(25):
        t = index / 24
        u = 1 - t
        points.append(tuple(u**3*a[k] + 3*u*u*t*b[k] + 3*u*t*t*c[k] + t**3*d[k] for k in range(2)))
    return points


def _scale(points):
    return [(round(x * SCALE), round(y * SCALE)) for x, y in points]


def _tapered(draw, control, weight, tone):
    points = _curve(*control)
    for i, (first, last) in enumerate(zip(points, points[1:])):
        size = max(1, round(SCALE * weight * (1 - .93 * i / 24)))
        draw.line(_scale((first, last)), width=size, fill=tone)


def render_dusk(size):
    width, height = size
    with Image.new("L", (width * SCALE, height * SCALE)) as mask:
        draw = ImageDraw.Draw(mask)
        draw.ellipse((1132, 80, 1316, 264), fill=221)
        draw.ellipse((1165, 60, 1330, 235), fill=0)

        # Asymmetric, tapered silhouette with small angular twigs and detached horizon marks.
        for points, weight, tone in (
            (((690, 305), (656, 273), (620, 247), (493, 208)), 12, 236),
            (((651, 272), (634, 242), (638, 198), (668, 172)), 5.6, 218),
            (((640, 234), (626, 220), (616, 210), (596, 204)), 2.5, 192),
            (((645, 208), (654, 201), (665, 203), (679, 194)), 2, 191),
            (((613, 255), (599, 235), (572, 219), (558, 182)), 4.1, 217),
            (((585, 227), (575, 223), (552, 227), (535, 219)), 1.9, 195),
            (((568, 207), (573, 195), (573, 177), (579, 164)), 1.7, 188),
            (((609, 253), (575, 257), (543, 264), (519, 252)), 4.0, 204),
            (((555, 262), (542, 270), (530, 281), (509, 282)), 2.5, 182),
            (((542, 223), (532, 218), (519, 213), (519, 204)), 1.8, 191),
            (((667, 288), (648, 292), (628, 297), (609, 290)), 3.6, 188),
            (((645, 297), (632, 300), (632, 306), (619, 309)), 1.6, 165),
        ):
            _tapered(draw, points, weight, tone)

        for controls in (
            # Deliberate unequal wing lengths; not an illustration of a particular species.
            (((418, 126), (434, 107), (451, 116), (460, 133)),
             ((460, 133), (462, 119), (477, 111), (493, 113))),
            (((497, 80), (509, 73), (519, 77), (523, 84)),
             ((523, 84), (531, 71), (542, 67), (554, 69))),
        ):
            for points in controls:
                _tapered(draw, points[::-1], 3.2, 204)
        for path in (
            [(292, 293), (363, 291), (397, 290)],
            [(376, 286), (406, 284), (451, 285)],
            [(453, 276), (486, 273), (506, 272)],
        ):
            draw.line(_scale(path), fill=139, width=2)
        for x, y, radius in ((500, 136, 1.3), (561, 108, 1.2), (570, 55, 1.7)):
            nw, se = _scale(((x-radius, y-radius), (x+radius, y+radius)))
            draw.ellipse(nw + se, fill=158)

        art = Image.new("RGBA", size, (128, 127, 124, 0))
        with mask.resize(size, Image.Resampling.LANCZOS) as alpha:
            art.putalpha(alpha)
        return art
