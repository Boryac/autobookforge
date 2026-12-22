"""Original benign teaching plate: three states of an imaginary folded note."""
from random import Random

from PIL import Image, ImageDraw

FOLD_SIZE=(900,435)
FOLD_CREDIT="AutoBookForge 原创折页示意图"


def render_folding_plate():
    im=Image.new("RGB",FOLD_SIZE,(244,238,222))
    draw=ImageDraw.Draw(im)
    rng=Random(15681)
    dark=(51,67,72)
    paper=(252,246,227)
    shade=(214,196,159)
    edge=(103,111,99)
    moss=(118,153,132)
    ochre=(192,127,79)
    teal=(99,151,157)
    for i in range(1000):
        x,y=rng.randrange(900),rng.randrange(435)
        draw.point((x,y),fill=(237+i%7,230+i%6,212+i%8))

    def poly(points,color):
        draw.polygon(points,fill=color,outline=edge,width=2)
    def line(points,color,n=1):
        draw.line(points,fill=color,width=n)
    def shadow(x,w):
        draw.ellipse((x,271,x+w,302),fill=(226,217,194))
    def crease(ax,ay,bx,by):
        for n in range(0,20,3):
            f=n/20
            t=(n+1)/20
            line([(int(ax+(bx-ax)*f),int(ay+(by-ay)*f)),
                  (int(ax+(bx-ax)*t),int(ay+(by-ay)*t))],ochre,2)

    for i,x in enumerate((37,323,609),1):
        draw.rounded_rectangle((x,46,x+254,374),radius=13,fill=(249,244,227),outline=(213,201,168),width=2)
        for count in range(i):
            cx=x+127+(count-(i-1)/2)*18
            draw.ellipse((cx-4,86,cx+4,94),fill=dark)
        line([(x+73,323),(x+181,323)],(214,201,170))
        for j in range(5):
            dx=x+101+j*13
            line([(dx,330),(dx,335)],(225,213,185))

    shadow(80,157)
    poly([(82,179),(168,146),(247,185),(165,243)],paper)
    poly([(82,179),(165,243),(165,250),(82,187)],shade)
    poly([(165,243),(247,185),(247,192),(165,250)],(224,208,172))
    crease(128,162,205,215)
    line([(100,190),(142,220)],teal,3)
    line([(181,169),(223,190)],moss,3)
    # A raised cover makes the intermediate state legible as a different shape.
    shadow(361,170)
    poly([(365,216),(450,176),(532,215),(451,272)],paper)
    poly([(365,216),(451,272),(451,279),(365,223)],shade)
    poly([(420,191),(450,176),(510,143),(478,220)],moss)
    poly([(420,191),(478,220),(451,272),(390,237)],paper)
    line([(420,191),(478,220),(510,143)],dark,2)
    crease(420,191,478,220)
    line([(442,196),(483,166)],(158,183,154),2)
    poly([(488,128),(500,124),(501,136)],ochre)

    shadow(652,167)
    poly([(655,210),(729,169),(812,205),(747,256)],(228,211,173))
    poly([(655,205),(729,164),(812,200),(747,251)],paper)
    poly([(655,197),(729,155),(812,192),(747,242)],teal)
    poly([(655,197),(747,242),(747,251),(655,208)],shade)
    poly([(747,242),(812,192),(812,201),(747,251)],(225,211,175))
    line([(655,204),(747,248),(812,198)],paper)
    line([(669,200),(731,166),(791,192),(743,231),(669,200)],(172,204,192))
    crease(665,195,752,236)

    for x in (297,583):
        line([(x,212),(x+15,212)],edge,2)
        draw.polygon([(x+10,207),(x+17,212),(x+10,217)],fill=edge)
    for x,y in ((25,25),(875,25),(25,410),(875,410)):
        line([(x-5,y),(x+5,y)],(150,140,115))
        line([(x,y-5),(x,y+5)],(150,140,115))
    return im
