"""Original editorial aperture illustration. Concept only, not modeled light or data."""
from math import cos, exp, radians, sin
from random import Random

from PIL import Image, ImageDraw

SPECTRAL_SIZE = (900, 470)
SPECTRAL_CREDIT = "AutoBookForge 原创光阑概念版画"


def render_spectral():
    rng = Random(42826)
    im = Image.new("RGB", SPECTRAL_SIZE, (26, 38, 51))
    d = ImageDraw.Draw(im)

    field, rule, lead = (32, 49, 63), (70, 91, 100), (115, 145, 146)
    palette = ((110, 172, 165), (126, 192, 169), (192, 194, 128),
               (218, 172, 114), (204, 140, 127), (161, 135, 167))

    def stroke(points, color, width=1):
        d.line([(round(x), round(y)) for x, y in points], fill=color, width=width)
    def faint(color, t=.5):
        bg = (26, 38, 51)
        return tuple(round(b+(c-b)*t) for b,c in zip(bg,color))

    for y in range(66,420,24):
        for x in range(63,854,24):
            if rng.random() < .86:
                d.point((x, y), fill=field if (x+y)%3 else rule)
    d.rectangle((37,32,862,438),outline=field)
    for x,y in ((51,46),(848,46),(51,424),(848,424)):
        stroke([(x-5,y),(x+5,y)],rule)
        stroke([(x,y-5),(x,y+5)],rule)

    # Lower striations anchor the frame without adding a chart scale.
    for k in range(12):
        y=356+5*k
        x=99+11*k
        stroke([(x,y),(268+5*k,y)],faint(lead,.40-.018*k))
    for k in range(10):
        y=86+6*k
        x=666+9*k
        stroke([(x,y),(825,y)],faint(lead,.24+.02*k))

    aperture_x, aperture_y = 459, 235

    def arc(rx,ry,a,b,tilt=.0):
        points=[]
        for n in range(a,b+1,2):
            t=radians(n)
            x,y=rx*cos(t),ry*sin(t)
            points.append((aperture_x+x*cos(tilt)-y*sin(tilt),aperture_y+x*sin(tilt)+y*cos(tilt)))
        return points

    # Nested, partially open rings are luminous object contours, not engineering symbols.
    for rx,ry,a,b,c,n in ((112,132,31,326,rule,1),(99,121,22,340,lead,2),
                            (87,110,19,318,rule,1),(72,90,202,438,palette[0],2),
                            (66,80,214,325,lead,1),(51,66,34,264,rule,1)):
        stroke(arc(rx,ry,a,b,-.33),c,n)
    for angle in (*range(108,232,8),*range(283,339,8)):
        t=radians(angle)
        stroke([(aperture_x+107*cos(t),aperture_y+125*sin(t)),
                (aperture_x+118*cos(t),aperture_y+139*sin(t))],rule)
    for x,y,r in ((422,150,4),(531,166,3),(549,269,4),(392,300,3)):
        d.ellipse((x-r,y-r,x+r,y+r),outline=lead)

    def response(x, band, phase):
        t=(x-85)/730
        lift = (band-2.5)*54
        # Hand-composed projection: explicitly not a physically simulated propagation.
        upper=-(24+5*band)*sin(2.5*t)
        fan=lift/(1+exp(-20*(t-.58)))
        wiggle=sin(8*t+phase)*(3+abs(band-2.5))*sin(t*3.14)
        return 249+upper+fan+wiggle

    for i,c in enumerate(palette):
        for offset in (-6,0,6):
            path=[(x,response(x,i,i*.26)+offset*sin((x-85)/110)) for x in range(85,816,3)]
            stroke(path,c if not offset else faint(c,.46),2 if not offset else 1)
        for x in (93, 173+i*2, 736+i*4, 805):
            y=response(x,i,i*.26)
            d.ellipse((x-2,y-2,x+2,y+2),fill=c)
    for i in range(6):
        x=810+i*3
        y=response(810,i,i*.26)
        stroke([(x+9,y),(x+20,y)],faint(palette[i],.55))
    return im
