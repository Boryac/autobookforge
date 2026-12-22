"""Original stepped Deco fan cartouche, kept inside the right-hand chapter inset."""
from math import cos, radians, sin

from PIL import Image, ImageDraw


def render_deco(size):
    scale = 2
    with Image.new("L", (size[0]*scale, size[1]*scale)) as mask:
        pen = ImageDraw.Draw(mask)

        def stroke(points, ink, weight=1):
            pen.line([(round(x*scale), round(y*scale)) for x, y in points],
                     fill=ink, width=weight*scale, joint="curve")

        # Open lower frame: nested stepped lintels and verticals, no heavy outer box.
        for inset, ink in ((0, 158), (10, 88), (20, 56)):
            left, right = 428 + inset, 676 - inset
            stroke([(left, 254), (left, 137+inset), (left+17, 137+inset),
                    (left+17, 112+inset), (left+39, 112+inset),
                    (left+39, 86+inset), (right-39, 86+inset),
                    (right-39, 112+inset), (right-17, 112+inset),
                    (right-17, 137+inset), (right, 137+inset), (right, 254)], ink)

        def fan(radius, angle):
            a = radians(angle)
            return 552 + radius*sin(a), 236 - radius*.81*cos(a)

        for radius, ink in ((65, 155), (79, 223), (89, 132)):
            stroke([fan(radius, n) for n in range(-72, 73, 2)], ink, 2 if radius == 79 else 1)
        for n in range(-72, 73, 12):
            stroke([fan(23, n), fan(89, n)], 181 if n % 24 == 0 else 111)
        for n in range(-66, 67, 12):
            stroke([fan(92, n), fan(99, n)], 115)
        diamond = [(552, 208), (567, 236), (552, 258), (537, 236), (552, 208)]
        stroke(diamond, 206, 2)
        stroke([(552, 220), (560, 236), (552, 246), (544, 236), (552, 220)], 132)

        # Sparse horizontal ornaments release the frame toward the title's negative space.
        for y, inner, outer, ink in ((219, 20, 63, 88), (234, 30, 82, 66), (249, 11, 48, 100)):
            stroke([(428-outer, y), (428-inner, y)], ink)
        for y, width, ink in ((269, 178, 126), (279, 124, 87), (287, 74, 57)):
            stroke([(552-width//2, y), (552+width//2, y)], ink)
        for x in (428, 676):
            stroke([(x-4, 259), (x, 263), (x+4, 259), (x, 255), (x-4, 259)], 122)

        image = Image.new("RGBA", size, (118, 112, 104, 0))
        with mask.resize(size, Image.Resampling.LANCZOS) as alpha:
            image.putalpha(alpha)
        return image
