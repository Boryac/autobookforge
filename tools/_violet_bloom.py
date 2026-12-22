"""Original colored botanical plate; imaginary iris-like bloom, not a species plate."""
from random import Random

from PIL import Image, ImageDraw

BLOOM_SIZE = (900, 560)
BLOOM_CREDIT = "AutoBookForge 原创彩色花卉版画"


def _curve(start, *segments):
    points = [start]
    for a, b, finish in segments:
        sx, sy = points[-1]
        for k in range(1, 27):
            t = k/26
            u = 1-t
            points.append((round(u**3*sx + 3*u*u*t*a[0] + 3*u*t*t*b[0] + t**3*finish[0]),
                           round(u**3*sy + 3*u*u*t*a[1] + 3*u*t*t*b[1] + t**3*finish[1])))
    return points


def render_bloom():
    rng = Random(73471)
    im = Image.new("RGB", BLOOM_SIZE, (245, 233, 207))
    d = ImageDraw.Draw(im)
    for i in range(3300):
        x, y = rng.randrange(900), rng.randrange(560)
        ink = rng.choice(((239, 226, 199), (241, 229, 205), (250, 239, 217), (234, 221, 193)))
        d.line((x, y, x+(i % 4), y), fill=ink)
    d.rectangle((31, 28, 868, 531), outline=(179, 157, 120))
    d.rectangle((36, 33, 863, 526), outline=(218, 198, 163))
    for x in (57, 842):
        for y in (50, 510):
            d.line(((x-6,y),(x,y-5),(x+6,y),(x,y+5),(x-6,y)), fill=(181, 151, 106))

    def line(start, segments, fill, n=1):
        d.line(_curve(start, *segments), fill=fill, width=n, joint="curve")

    green, shade = (114, 125, 78), (68, 88, 60)
    for start, controls in (
        ((431, 505), (((461, 417), (450, 325), (502, 221)),)),
        ((427, 509), (((380, 417), (341, 337), (326, 256)),)),
    ):
        line(start, controls, shade, 10)
        line((start[0]+1,start[1]), controls, (145, 145, 86), 4)

    # Swords are asymmetrical filled blades, each with a curved midrib and tapering lines.
    for root, peak, left, right in (
        ((414, 506), (178, 272), (300, 483), (288, 390)),
        ((424, 509), (222, 354), (300, 490), (288, 443)),
        ((433, 508), (299, 295), (359, 481), (345, 401)),
        ((438, 501), (666, 285), (539, 447), (558, 414)),
        ((444, 504), (711, 376), (574, 485), (601, 448)),
        ((437, 505), (585, 337), (507, 442), (514, 421)),
    ):
        side = _curve(root, (left, (peak[0]+18 if peak[0]<400 else peak[0]-30, peak[1]+70), peak),
                      ((peak[0]+36 if peak[0]<400 else peak[0]-38, peak[1]+35), right, root))
        d.polygon(side, fill=green, outline=shade, width=2)
        for j in range(4):
            mid = ((left[0]+right[0])//2+j*2-3, (left[1]+right[1])//2+j*5)
            line(root, ((mid, ((mid[0]+peak[0])//2, (mid[1]+peak[1])//2), peak),),
                 (161, 157, 92) if j<2 else (89, 107, 66))

    # Main corolla built from drawn contours and pigment facets, not repeated ellipses.
    dark, rim, shadow, violet, light = (89,62,80), (117,73,91), (138,85,107), (171,118,146), (208,150,175)
    petal_data = (
        ((506,210), (((480,189),(446,162),(454,126)),((455,102),(482,96),(492,69)),
                       ((515,61),(555,79),(557,106)),((559,157),(526,164),(506,210))), violet),
        ((504,213), (((522,178),(557,144),(603,138)),((624,130),(641,145),(668,153)),
                       ((678,178),(663,197),(629,207)),((585,221),(543,192),(504,213))), light),
        ((504,212), (((476,206),(431,221),(397,200)),((368,183),(375,157),(387,145)),
                       ((401,143),(425,129),(447,139)),((483,146),(475,188),(504,212))), (183,128,153)),
        ((506,214), (((526,207),(564,206),(590,225)),((617,244),(632,259),(669,266)),
                       ((672,290),(641,312),(611,306)),((579,305),(552,279),(538,253)),
                       ((525,233),(513,229),(506,214))), shadow),
        ((502,213), (((470,203),(428,226),(392,235)),((377,241),(353,232),(337,246)),
                       ((340,272),(374,295),(407,288)),((454,278),(474,245),(502,213))), violet),
        ((511,213), (((539,226),(537,260),(562,280)),((583,302),(574,331),(550,344)),
                       ((529,348),(488,333),(491,304)),((490,267),(516,250),(511,213))), (181,119,147)),
    )
    marks = ((502,89),(616,157),(404,161),(621,278),(370,252),(546,320))
    for i, (start, segments, fill) in enumerate(petal_data):
        outline = _curve(start, *segments)
        d.polygon(outline, fill=fill, outline=rim, width=2)
        x, y = marks[i]
        # Speckled pigment fades toward the outer lobes; sampled only on this solid petal.
        x0, x1 = min(px for px, _ in outline), max(px for px, _ in outline)
        y0, y1 = min(py for _, py in outline), max(py for _, py in outline)
        for j in range(740):
            px, py = rng.randint(x0, x1), rng.randint(y0, y1)
            depth = 1 - min(1, ((px-start[0])**2+(py-start[1])**2)**.5 / 130)
            if rng.random() < .24 + .7*depth and im.getpixel((px,py)) == fill:
                pigment = tuple(max(0, c-9-round(15*depth)) for c in fill)
                d.point((px,py), fill=pigment)
                if j%4 == 0 and im.getpixel((px+1,py)) == fill:
                    d.point((px+1,py), fill=pigment)
        pivot = ((x*2+start[0])//3, (y*2+start[1])//3)
        for j in range(-5, 6):
            finish = (x+j*3, y+(j%3)*3)
            line(start, ((((start[0]+pivot[0])//2+j, (start[1]+pivot[1])//2+2*j),
                          (pivot[0]+j*4, pivot[1]-j), finish),),
                 (149,92,120) if j % 3 == 0 else (203,146,168), 2 if j in (-3,0,3) else 1)
        for k in range(4):
            offset = 7+k*8
            fragment = outline[offset:offset+6+(i%3)]
            d.line(fragment, fill=dark if k%2 else (222,166,185), width=2)

    # Younger profile turned away and a dry ochre throat in the main bloom.
    child = _curve((326, 275), ((308,264),(297,251),(294,231)),
                   ((280,215),(281,187),(303,182)), ((316,176),(328,197),(341,203)),
                   ((356,219),(349,237),(344,249)), ((339,264),(333,270),(326,275)))
    d.polygon(child, fill=shadow, outline=rim, width=2)
    for i in range(6):
        line((325+i,261-i), (((324+i,237),(310+i,220),(304+4*i,196+i*2)),), light)
    line((324,271), (((320,258),(315,248),(311,238)),), shade, 3)
    line((328,269), (((334,256),(342,248),(343,235)),), green, 3)
    d.polygon(_curve((492,212), ((503,198),(514,189),(524,199)),
                     ((521,207),(530,220),(531,237)), ((517,227),(507,222),(492,212))),
              fill=(201,153,71), outline=(144,107,54), width=1)
    for i in range(37):
        t = i/36
        px = round(505+21*t+rng.randrange(-3,4))
        py = round(202+31*t+rng.randrange(-4,5))
        d.point((px, py), fill=(92,69,47))
    return im
