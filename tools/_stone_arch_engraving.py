"""An invented three-arch crossing etched on a quiet paper field."""
from math import cos, pi, sin
from random import Random

from PIL import Image, ImageDraw

STONE_ARCH_SIZE = (900, 420)
STONE_ARCH_CREDIT = "AutoBookForge 程序建筑版画"
PAPER = (243, 238, 224)
DARK = (87, 83, 73)
MID = (124, 119, 101)
ETCH = (169, 161, 139)
RIVER = (199, 193, 173)
STONE = (222, 215, 195)
SCALE = 2
# Decreasing rises and spans indicate pictorial recession, not engineering dimensions.
_SPANS = ((221, 412, 64), (452, 593, 57), (631, 728, 45))


def _scale(points):
    return [(round(x * SCALE), round(y * SCALE)) for x, y in points]


def _line(draw, points, ink, width=.6):
    draw.line(_scale(points), fill=ink, width=max(1, round(width * SCALE)), joint="curve")


def _spring(x):
    return 292 - .147 * (x - 190)


def _arch(lo, hi, height, margin=0, dx=0, dy=0):
    points = []
    for step in range(33):
        angle = pi * step / 32
        x = (lo + hi) / 2 - ((hi - lo) / 2 + margin) * cos(angle)
        points.append((x + dx, _spring(x) - (height + margin) * sin(angle) + dy))
    return points


def _front(canvas, *, dx=0, dy=0, back=False):
    w, h = canvas.size
    def shift(points):
        return [(x + dx, y + dy) for x, y in points]

    with Image.new("RGBA", (w, h)) as stone:
        draw = ImageDraw.Draw(stone)
        face = [(183, 219), (747, 130), (749, 241), (192, 337)]
        draw.polygon(_scale(shift(face)), fill=(161, 152, 130) if back else STONE)
        top, start = 218, 192
        for row in range(1, 14):
            y = top + row * 8
            for i in range(10):
                x = start + i * 58 + (29 if row % 2 else 0)
                if x >= 738:
                    break
                end = min(x + 57, 747)
                # The straight dry lines share the deck's pictorial direction.
                slope = lambda u: y - .159 * (u - start)
                if slope(end) > 241 + .173 * (749 - end):
                    continue
                _line(draw, shift(((x, slope(x)), (end, slope(end)))), ETCH if back else (195, 184, 157), .5)
                if (row + i) % 3:
                    _line(draw, shift(((x, slope(x)), (x, slope(x) + 6))), ETCH, .5)

        rng = Random(71)
        for left, right in ((193, 214), (414, 451), (595, 627), (729, 747)):
            for n in range(24):
                x = rng.uniform(left, right - 3)
                y = _spring(x) + rng.uniform(-22, 23)
                _line(draw, shift(((x, y), (x + rng.uniform(1, 4), y - rng.uniform(2, 6)))),
                      MID if back else ETCH, .5)

        for lo, hi, rise in _SPANS:
            inside, outside = _arch(lo, hi, rise, dx=dx, dy=dy), _arch(lo, hi, rise, margin=8, dx=dx, dy=dy)
            cut = inside + [(hi + dx, 371 + dy), (lo + dx, 371 + dy)]
            draw.polygon(_scale(cut), fill=(0, 0, 0, 0))
            _line(draw, outside, ETCH if back else MID, .8)
            _line(draw, inside, DARK, 1.25 if not back else .7)
            for step in range(0, 33, 3):
                _line(draw, (inside[step], outside[step]), MID, .55)
            for x in (lo, hi):
                bottom = 241 + .173 * (749 - x)
                _line(draw, shift(((x, _spring(x)), (x, bottom))), DARK, .75)

        for a, b in (((183, 219), (747, 130)), ((192, 337), (220, 332)),
                     ((414, 298), (448, 293)), ((596, 268), (630, 262)), ((729, 244), (749, 241))):
            _line(draw, shift((a, b)), DARK, 1.3 if not back else .65)
        canvas.alpha_composite(stone)


def render_stone_arch():
    width, height = STONE_ARCH_SIZE
    with Image.new("RGBA", (width * SCALE, height * SCALE), PAPER) as canvas:
        draw = ImageDraw.Draw(canvas)
        # Sparse shore and one small terraced gable behind the crossing, not a real site.
        for pts in (
            [(606, 174), (688, 160), (739, 156), (776, 155), (799, 149), (851, 144)],
            [(663, 156), (706, 147), (735, 146)], [(788, 169), (825, 162), (866, 159)],
            [(76, 344), (133, 340), (165, 341), (188, 334)],
            [(141, 356), (180, 353), (221, 355)], [(457, 341), (494, 341), (552, 331)],
            [(521, 347), (567, 342), (606, 339)], [(626, 304), (690, 292), (746, 284)],
            [(741, 303), (787, 291), (845, 289)], [(258, 368), (302, 370), (375, 361)],
        ):
            _line(draw, pts, RIVER, .65)
        for a, b in (
            ((760, 139), (760, 116)), ((795, 137), (795, 112)), ((760, 116), (776, 107)),
            ((776, 107), (800, 114)), ((779, 107), (792, 100)), ((791, 100), (812, 106)),
            ((808, 107), (808, 136)), ((766, 126), (788, 123)), ((773, 127), (773, 136)),
            ((786, 125), (786, 133)), ((800, 119), (806, 117)),
        ):
            _line(draw, (a, b), ETCH, .6)
        _front(canvas, dx=28, dy=-20, back=True)
        _front(canvas)
        draw.polygon(_scale(((183, 219), (211, 199), (775, 110), (747, 130))), fill=(206, 199, 176))
        for n in range(12):
            x = 238 + 43 * n
            y = 219 - .158 * (x - 183)
            _line(draw, ((x, y), (x+11, y-9)), ETCH, .5)
        _line(draw, ((183, 219), (747, 130), (775, 110)), DARK, 1.3)
        _line(draw, ((211, 199), (775, 110)), MID, .9)
        with canvas.convert("RGB") as rgb:
            return rgb.resize(STONE_ARCH_SIZE, Image.Resampling.LANCZOS)
