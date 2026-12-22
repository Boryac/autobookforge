"""Original, deliberately non-quantitative editorial geometry."""
from PIL import Image, ImageDraw

SIGNAL_SIZE = (900, 420)
SIGNAL_CREDIT = "AutoBookForge 程序几何图版"
PAPER = (243, 241, 232)
GRAPHITE = (36, 53, 55)
TEAL = (71, 127, 122)
SEA = (160, 192, 179)
RULE = (163, 175, 167)
GRID = (219, 222, 212)


def render_signal_geometry():
    # Supersampling keeps diagonals and the outlined ring clean without introducing new fonts.
    with Image.new("RGB", tuple(n * 2 for n in SIGNAL_SIZE), PAPER) as paper:
        draw = ImageDraw.Draw(paper)

        def coords(points):
            return [(x * 2, y * 2) for x, y in points]

        def line(points, color, width=1):
            draw.line(coords(points), fill=color, width=width * 2)

        def poly(points, color):
            draw.polygon(coords(points), fill=color)

        def circle(box, color, width):
            draw.ellipse(tuple(n * 2 for n in box), outline=color, width=width * 2)

        # A partial construction grid with two deliberately open edges. No scales or labels.
        for x in range(326, 800, 42):
            line(((x, 75), (x, 328)), GRID)
        for y in range(76, 330, 42):
            line(((326, y), (791, y)), GRID)
        line(((339, 72), (306, 72), (306, 105)), RULE)
        line(((765, 338), (800, 338), (800, 305)), RULE)

        # Three overlapping planes: low stable graphite, an ascending teal plane,
        # and a sliver of the reverse face. An open optical ring interrupts the hierarchy.
        poly(((379, 283), (538, 112), (596, 112), (490, 283)), GRAPHITE)
        poly(((510, 280), (658, 98), (760, 98), (622, 280)), TEAL)
        poly(((622, 280), (760, 98), (760, 135), (650, 280)), SEA)
        circle((418, 132, 574, 288), PAPER, 6)
        circle((419, 133, 573, 287), GRAPHITE, 2)
        line(((598, 113), (613, 91), (646, 91)), TEAL)
        line(((550, 282), (473, 336), (411, 336)), GRAPHITE)
        line(((411, 336), (284, 336), (254, 307)), RULE)
        line(((662, 280), (696, 280), (741, 232), (777, 232)), GRAPHITE)
        # Sparse solid anchors mark the composition only; they encode no values.
        for x, y, radius, color in ((306, 105, 3, RULE), (646, 91, 3, TEAL),
                                     (777, 232, 3, GRAPHITE), (254, 307, 2, RULE)):
            draw.ellipse(((x-radius)*2, (y-radius)*2, (x+radius)*2, (y+radius)*2), fill=color)
        return paper.resize(SIGNAL_SIZE, Image.Resampling.LANCZOS)
