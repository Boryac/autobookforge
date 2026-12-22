"""Original chart-inspired maritime illustration: invented coast, no navigational data."""
from math import cos, exp, sin
from random import Random

from PIL import Image, ImageDraw

MARITIME_SIZE = (900, 510)
MARITIME_CREDIT = "AutoBookForge 原创海岸线版画"


def render_maritime():
    rng = Random(71039)
    width, height = MARITIME_SIZE
    im = Image.new("RGB", MARITIME_SIZE, (235, 222, 192))
    d = ImageDraw.Draw(im)
    night, teal, foam, dry = (33, 60, 69), (64, 104, 107), (143, 164, 147), (207, 188, 151)
    d.rectangle((30, 31, 869, 479), fill=night)
    d.rectangle((24, 25, 875, 485), outline=(125, 113, 84))

    def shore(y):
        return (652 - 28*sin(y/42) + 16*sin(y/18) + 56*exp(-((y-145)/68)**2)
                - 106*exp(-((y-290)/46)**2) + 88*exp(-((y-394)/50)**2))

    def inkline(points, color, n=1):
        d.line([(round(x),round(y)) for x,y in points], fill=color,width=n)

    # Fine dragged ink grain leaves breathing space around the lone vessel.
    for i in range(1550):
        x,y=rng.randrange(33,866),rng.randrange(35,476)
        g=rng.choice(((39,68,76),(42,74,80),(34,65,74),(50,83,86)))
        inkline([(x,y),(min(x+rng.randrange(1,8),867),y+(i%3==0))],g)

    for i, inset in enumerate((10,17,28,43,62,87,123)):
        points = [(shore(y)-inset+sin(y/30+i)*inset*.10, y) for y in range(33,478,3)]
        inkline(points, foam if i in (0,3) else teal, 2 if i==0 else 1)
    for j in range(20):
        # Long waves slant into the bay; interrupted ties keep them from becoming a grid.
        x0 = 60+j*7
        span = 310+j*5
        points = []
        for x in range(x0,x0+span,3):
            u=(x-x0)/span
            base = 229+j*11
            y=base-64*u+12*sin(u*6.3+j*.21)+29*u*u
            if y>474:
                break
            points.append((x,y))
        if len(points)>2:
            inkline(points, (56+j%3*5,91+j%3*5,95+j%3*4))
            if j%5==0:
                cut=points[len(points)//3:len(points)//2]
                inkline(cut,(111,144,138))
    # Irregular parchment shore with smaller islands, no place names or coordinates.
    coast = [(shore(y), y) for y in range(31,480,2)]
    d.polygon([*[(round(x),y) for x,y in coast], (869,479),(869,31)],fill=(218,200,162))
    inkline(coast, (238,218,174), 3)
    for i in range(1100):
        y=rng.randrange(33,477)
        left=round(shore(y))+9
        if left>=860:
            continue
        x=rng.randrange(left,864)
        tone=rng.choice((dry,(227,211,172),(197,176,136),(208,189,148)))
        inkline([(x,y),(min(868,x+rng.randrange(1,8)),y+rng.randrange(-1,2))],tone)
    for j in range(7):
        offset=25+j*12
        run=[]
        for y in range(32,478,3):
            x=shore(y)+offset+10*cos(y/30+j*.4)+j*1.2*sin(y/21)
            if x>861:
                if len(run)>1: inkline(run,(174,153,114))
                run=[]
            else:
                run.append((x,y))
        if len(run)>1: inkline(run,(174,153,114))
    for cx,cy,rx,ry in ((581,235,24,8),(557,255,12,5),(609,345,16,6)):
        path=[(cx-rx,cy),(cx-rx//2,cy-ry//2),(cx,cy-ry),
              (cx+rx//2,cy-ry//3),(cx+rx,cy+1),(cx,cy+ry)]
        d.polygon(path,fill=(218,200,162),outline=(229,208,166))
        inkline([(x-5,y+5) for x,y in path[2:]], foam)
    # Human-scale sail, rig and interrupted wake; not a location symbol.
    d.polygon([(309,283),(349,282),(339,290),(318,290)],fill=(218,177,105))
    d.polygon([(328,238),(328,279),(308,278)],fill=(237,224,182))
    d.polygon([(331,251),(331,280),(346,277)],fill=(166,159,118))
    inkline([(330,235),(330,284)],(238,218,175))
    for x,y,n in ((267,287,44),(277,294,30),(245,296,48),(298,302,41),(344,292,19)):
        inkline([(x,y),(x+n,y+1)],(117,148,139))
    # Edge marks suggest original print registration only.
    for x,y in ((42,43),(855,43),(42,466),(855,466)):
        d.line((x-6,y,x+6,y),fill=(170,152,114))
        d.line((x,y-6,x,y+6),fill=(170,152,114))
    return im
