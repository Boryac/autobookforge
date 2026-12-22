"""Two original picture-book scenes using one consistent fox/lantern character sheet."""

from random import Random

from PIL import Image, ImageDraw

FOX_SIZE = (900, 520)
FOX_CREDIT = "AutoBookForge 原创连续童书小狐图"


def _fox(draw, x, y, *, scale, facing, walking):
    rust, orange, light = (170,78,49), (217,118,65), (255,215,157)
    muzzle, dark, scarf = (255,232,190), (55,46,48), (45,114,110)

    def pt(dx,dy):
        return (round(x+dx*scale*facing), round(y+dy*scale))
    def oval(box, color):
        a,b=pt(*box[:2]),pt(*box[2:])
        draw.ellipse((min(a[0],b[0]),a[1],max(a[0],b[0]),b[1]),fill=color)
    def poly(points,color):
        draw.polygon([pt(*p) for p in points],fill=color)
    def stroke(points,color,n):
        draw.line([pt(*p) for p in points],fill=color,width=max(1,round(n*scale)))

    # Shared turnaround: identical head, belly, ear shapes, blush and scarf in both panels.
    oval((-91,-25,-20,21),rust)
    oval((-94,-21,-62,15),muzzle)
    oval((-68,-30,24,29),orange)
    if walking:
        oval((-41,4,-18,35),rust)
        oval((-6,14,18,40),dark)
    else:
        oval((-41,9,-15,35),rust)
        oval((-20,16,10,39),dark)
    oval((-41,-48,40,31),orange)
    oval((-16,-17,39,24),light)
    oval((1,-4,38,22),muzzle)
    poly([(-37,-43),(-45,-90),(-12,-63),(-6,-45)],orange)
    poly([(-40,-80),(-16,-61),(-29,-55)],rust)
    poly([(5,-45),(19,-89),(34,-53),(34,-39)],orange)
    poly([(18,-77),(28,-53),(12,-56)],rust)
    oval((-45,-60,43,1),orange)
    oval((2,-32,17,-16),dark)
    oval((7,-31,11,-27),muzzle)
    oval((32,-16,46,-7),dark)
    oval((-8,-15,3,-9),(228,137,112))
    stroke([(18,-5),(23,-2),(30,-3)],rust,2)
    oval((-41,-1,16,12),scarf)
    poly([(-33,3),(-28,11),(-51,24),(-50,18),(-57,22),(-61,11)],scarf)
    stroke([(-44,14),(-37,11),(-31,8)],(96,154,143),2)
    oval((-4,1,22,23),orange)
    stroke([(14,13),(32,11),(42,4)] if walking else [(12,16),(30,12),(45,10)],rust,7)
    return pt(47,7 if walking else 12)


def _lantern(draw,x,y,lit):
    shell=(151,88,57)
    draw.arc((x-9,y-27,x+9,y-8),180,360,fill=shell,width=3)
    draw.rounded_rectangle((x-14,y-15,x+14,y+13),radius=4,
                           fill=(254,214,117) if lit else (229,164,83),outline=shell,width=3)
    draw.line((x,y-14,x,y+12),fill=shell,width=2)
    draw.rectangle((x-14,y+12,x+14,y+16),fill=shell)


def _hills(d,night):
    # Each scene is deliberately composed differently, not recropped art or a palette variant.
    if night:
        d.ellipse((660,52,737,129),fill=(237,220,171))
        d.polygon([(0,294),(84,240),(143,218),(256,245),(355,192),(447,228),
                   (539,210),(629,263),(741,222),(900,274),(900,520),(0,520)],fill=(73,104,107))
        for x,y in ((85,239),(141,228),(778,211),(820,230),(854,218),(703,242)):
            d.polygon([(x-29,y+82),(x,y),(x+29,y+82)],fill=(46,80,89))
        # Stream curves forward and frames the bridge from lower left.
        rows=((0,480),(0,402),(126,364),(271,369),(392,420),(512,418),(652,397),
              (900,429),(900,520),(0,520))
        d.polygon(rows,fill=(67,124,135))
        d.line(rows[1:-2],fill=(144,177,169),width=3)
        for a,b,y in ((40,168,420),(91,193,445),(301,439,469),(541,718,448),(661,786,479)):
            d.arc((a,y,b,y+15),20,170,fill=(144,177,169),width=2)
        d.polygon([(455,380),(688,375),(720,409),(466,418)],fill=(174,125,82))
        d.line([(454,383),(689,378),(720,409),(466,418),(454,383)],fill=(91,77,68),width=3)
        for x in range(478,700,25):
            d.line((x,382,x+10,413),fill=(116,89,64),width=2)
        for x in (465,700):
            d.line((x,359,x,413),fill=(119,91,65),width=5)
    else:
        d.ellipse((113,64,204,155),fill=(250,207,121))
        d.polygon([(0,312),(117,204),(199,227),(319,178),(404,214),(543,181),(635,237),
                   (744,173),(900,224),(900,520),(0,520)],fill=(174,184,113))
        d.polygon([(0,355),(163,303),(276,312),(408,283),(518,307),(661,290),
                   (900,315),(900,520),(0,520)],fill=(142,165,108))
        d.polygon([(0,487),(108,446),(271,435),(410,407),(537,410),(687,366),(900,354),
                   (900,464),(662,454),(467,457),(295,497),(235,520),(0,520)],fill=(220,184,123))
        # Broad trunk and crown frame the little fox on left; light path exits right.
        d.polygon([(112,108),(149,112),(163,281),(189,389),(126,394),(131,314),(117,246),(79,215),(87,201),(127,224)],
                  fill=(142,96,66))
        d.ellipse((14,89,191,237),fill=(109,151,107))
        d.ellipse((83,55,228,196),fill=(123,164,108))
        d.ellipse((8,135,139,236),fill=(102,143,103))


def render_fox(scene):
    night=scene=="fox-lantern-creek"
    bg=(71,103,124) if night else (243,217,156)
    im=Image.new("RGB",FOX_SIZE,bg)
    d=ImageDraw.Draw(im)
    _hills(d,night)
    rng=Random(4873 if night else 8091)
    for i in range(1040):
        x,y=rng.randrange(900),rng.randrange(520)
        old=im.getpixel((x,y))
        tone=tuple(min(255,max(0,p+(14 if i%4 else -13))) for p in old)
        d.line((x,y,x+i%3,y),fill=tone)
    for i in range(47 if night else 70):
        x=rng.randrange(33,869)
        if night:
            y=rng.randrange(82,275)
            if i%4==0:
                d.ellipse((x,y,x+3,y+3),fill=(227,207,148))
        else:
            y=rng.randrange(350,501)
            if (x<270 or x>655) and i%2==0:
                d.line((x,y,x-3,y-10),fill=(82,123,89),width=2)
                d.ellipse((x-5,y-12,x-1,y-8),fill=(247,220,142))
    if night:
        d.ellipse((534,383,690,413),fill=(118,101,78))
        light_x,light_y=554,377
        glow=ImageDraw.Draw(im,"RGBA")
        for radius in range(51,16,-3):
            glow.ellipse((light_x-radius,light_y-radius,light_x+radius,light_y+radius),
                         fill=(249,193,112,11))
        palm=_fox(d,616,348,scale=1.16,facing=-1,walking=True)
        _lantern(d,palm[0]-7,palm[1]+21,True)
    else:
        d.ellipse((255,413,455,438),fill=(176,153,103))
        for x,y in ((42,488),(65,463),(781,472),(817,487),(866,460)):
            d.line((x,y,x-7,y-18),fill=(106,142,95),width=2)
            d.line((x,y,x+7,y-11),fill=(106,142,95),width=2)
        palm=_fox(d,368,378,scale=1.35,facing=1,walking=False)
        _lantern(d,palm[0]+13,palm[1]+25,False)
    d.rectangle((14,14,885,505),outline=(228,217,181) if night else (246,231,191),width=2)
    return im
