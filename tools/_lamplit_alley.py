"""An original nocturnal linocut alley, without sampled imagery or exact place."""
from random import Random

from PIL import Image, ImageDraw

ALLEY_SIZE = (900, 480)
ALLEY_CREDIT = "AutoBookForge 原创夜巷版刻"


def render_alley():
    rng = Random(20861)
    w, h = ALLEY_SIZE
    im = Image.new("RGB", ALLEY_SIZE, (37, 48, 56))
    p = ImageDraw.Draw(im)

    ink, cold, warm = (24, 30, 35), (58, 74, 75), (180, 126, 74)
    scrape, blue, edge = (48, 61, 62), (77, 90, 84), (104, 103, 87)
    def line(points, color, n=1):
        p.line(points, fill=color, width=n)

    # Scraped sky and diminishing roofs stay behind the street silhouette.
    for i in range(315):
        x, y = rng.randrange(180, 742), rng.randrange(1, 288)
        tone = rng.choice(((40, 52, 59), (43, 55, 61), (49, 63, 65)))
        line([(x, y), (x+rng.randrange(2, 22), y+rng.randrange(-1, 2))], tone)
    p.ellipse((514, 49, 593, 128), fill=(162, 156, 117))
    for i in range(28):
        y = 57 + i*2
        x = 551 + rng.randrange(-19, 20)
        line([(x, y), (x+rng.randrange(2, 13), y)], rng.choice(((138, 133, 104), (151, 145, 111))))
    p.polygon([(292, 285), (321, 179), (384, 171), (414, 217), (434, 215),
               (450, 183), (515, 192), (541, 238), (567, 212), (618, 222), (657, 320),
               (294, 334)], fill=(47, 61, 64))
    line([(317, 207), (384, 197), (425, 246), (450, 205), (515, 211), (555, 264),
          (567, 232), (617, 239), (651, 295)], blue, 2)
    for x, y in ((385, 226), (426, 260), (464, 229), (481, 230), (508, 235), (577, 253)):
        p.rectangle((x, y, x+5, y+12), fill=warm)
    p.polygon([(0, 480), (258, 320), (472, 302), (610, 327), (899, 447), (899, 479)], fill=(61, 69, 65))
    for y in range(318, 480, 4):
        t = (y-302) / 178
        half = 50 + int(400*t)
        line([(474-half, y), (474+half, y)], (63+int(t*9), 71+int(t*7), 66+int(t*3)))
    p.polygon([(453, 312), (476, 307), (555, 372), (651, 479), (413, 479), (478, 398)], fill=(94, 92, 74))
    for i in range(410):
        y = rng.randrange(308, h)
        t = (y-302)/178
        x = rng.randrange(max(0, int(381-389*t)), min(w, int(560+365*t)))
        length = rng.randrange(3, 4+int(34*t))
        tone = rng.choice((scrape, (70, 79, 73), blue, (103, 100, 79), (122, 107, 78)))
        line([(x, y), (x+length, y+rng.randrange(-1, 2))], tone, 2 if y > 400 else 1)
    for x in (52, 150, 256, 344, 536, 642, 754, 830):
        line([(474, 309), (x, 479)], (58, 65, 61))

    # Opposing eaves and hand-cut wall marks: larger blocks nearest the viewer.
    left = [(0, 41), (82, 36), (150, 87), (247, 110), (281, 165),
            (333, 182), (378, 298), (338, 326), (241, 363), (0, 457)]
    right = [(898, 12), (838, 46), (808, 93), (715, 113), (684, 157),
             (635, 175), (589, 286), (620, 318), (718, 367), (899, 469)]
    p.polygon(left, fill=(31, 44, 47), outline=ink, width=3)
    p.polygon(right, fill=(32, 41, 45), outline=ink, width=3)
    p.polygon([(0, 167), (106, 102), (235, 129), (250, 359),
               (170, 387), (0, 459)], fill=(39, 53, 54))
    p.polygon([(899, 140), (805, 107), (717, 144), (718, 367),
               (790, 405), (899, 470)], fill=(42, 54, 55))

    for leftside in (True, False):
        for i in range(430):
            y = rng.randrange(100, 414)
            inner = int(224 + (y-100)*.35) if leftside else int(728 - (y-100)*.28)
            x = rng.randrange(8, inner) if leftside else rng.randrange(inner, 895)
            # Grain stops before the bottom silhouette to preserve perspective.
            floor = 436-x*.34 if leftside else 435-(900-x)*.36
            if y >= floor:
                continue
            tone = rng.choice((scrape, (54, 66, 65), (44, 57, 59), (50, 62, 63)))
            if i % 3:
                line([(x, y), (x+rng.randrange(3, 17), y-1)], tone)
            else:
                line([(x, y), (x-1, y+rng.randrange(3, 11))], tone)
    for points in (
        [(0, 130), (113, 85), (264, 131), (292, 165), (335, 182)],
        [(0, 144), (114, 99), (267, 144), (298, 174), (335, 190)],
        [(0, 317), (124, 283), (249, 278), (355, 272)],
        [(899, 126), (808, 91), (708, 118), (673, 165), (635, 175)],
        [(899, 137), (809, 103), (713, 131), (677, 176), (634, 184)],
        [(899, 329), (802, 285), (702, 269), (613, 271)],
    ):
        line(points, cold, 4)
        line([(x, y-2) for x, y in points], blue)

    def window(x, y, width, height, tilt):
        corners = ((x, y), (x+width, y+tilt), (x+width, y+height+tilt), (x, y+height))
        p.polygon(corners, fill=warm, outline=ink, width=3)
        line([(x+5, y+5), (x+width-5, y+tilt+5)], (213, 157, 91), 2)
        line([(x+width//2, y+4), (x+width//2, y+height+tilt-3)], ink, 2)
        line([(x+3, y+height//2), (x+width-3, y+height//2+tilt)], ink, 2)
        line([(x-4, y+height+3), (x+width+4, y+height+tilt+3)], edge, 2)

    for rect in ((149, 187, 43, 59, 7), (280, 208, 22, 37, 5),
                 (690, 205, 27, 39, -4), (791, 169, 67, 76, -14)):
        window(*rect)
    # One lantern and shuttered door form the narrative focal point.
    p.polygon([(274, 287), (306, 281), (306, 333), (274, 341)], fill=ink)
    line([(279, 287), (279, 336)], edge)
    line([(315, 231), (319, 221), (339, 222), (334, 244)], ink, 3)
    p.polygon([(323, 243), (346, 241), (343, 260), (326, 262)], fill=(219, 168, 94), outline=ink)
    line([(334, 242), (334, 260)], (139, 98, 63))
    for x, y in ((332, 343), (342, 344), (374, 360), (388, 372), (611, 367), (668, 392)):
        line([(x, y), (x+9, y-1)], (165, 138, 84), 2)
    p.rectangle((0, 0, w-1, h-1), outline=(123, 112, 88), width=2)
    return im
