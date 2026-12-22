"""Two deterministic editorial cover structures with local type and original vectors."""
from __future__ import annotations

import re
import unicodedata

from PIL import Image, ImageDraw

EDITORIAL_STYLES = ("folio", "plate")
PAPER = (245, 241, 232)
INK = (42, 46, 43)
SUB = (86, 83, 73)
RULE = (165, 148, 111)
_NO_LINE_START = "，。、？！；：）》】」』〕〉”’"
_NO_LINE_END = "（《【「『〔〈“‘"


def _units(text):
    tokens = re.findall(r"[A-Za-z0-9][A-Za-z0-9.'’_-]*|.", text)
    grouped = []
    for token in tokens:
        if grouped and (unicodedata.combining(token[0]) or 0xFE00 <= ord(token[0]) <= 0xFE0F):
            grouped[-1] += token
        else:
            grouped.append(token)
    return grouped


def _wrap(text, draw, font, width):
    lines = []
    for paragraph in text.split("\n"):
        parts = _units(paragraph)
        start = 0
        while start < len(parts):
            while start < len(parts) and parts[start].isspace():
                start += 1
            if start == len(parts):
                break
            end = start
            while end < len(parts):
                trial = "".join(parts[start:end+1]).rstrip()
                box = draw.textbbox((0,0), trial, font=font, anchor="lt")
                if box[2] - box[0] > width:
                    break
                end += 1
            while start < end < len(parts) and (parts[end][0] in _NO_LINE_START or parts[end-1][-1] in _NO_LINE_END):
                end -= 1
            if end == start:
                return None
            lines.append("".join(parts[start:end]).rstrip())
            start = end
    return lines


def _face(load_font, size, kind, text):
    for requested in (kind, "regular", "bold"):
        font = load_font(size, requested)
        unknown = font.getmask("\U0010FFFF")
        missing = unknown.size, bytes(unknown)
        ok = True
        for char in set(text):
            if char.isspace() or unicodedata.combining(char) or 0xFE00 <= ord(char) <= 0xFE0F:
                continue
            mask = font.getmask(char)
            if (mask.size, bytes(mask)) == missing:
                ok = False
                break
        if ok:
            return font
    raise ValueError("Selected editorial cover needs a local font with the manuscript characters.")


def _paint(draw, load_font, text, *, region, start_size, min_size, kind, fill, centered, max_lines):
    if not text:
        return
    x, y, width, height = region
    for size in range(start_size, min_size-1, -max(1, start_size//48)):
        font = _face(load_font, size, kind, text)
        wrapped = _wrap(text, draw, font, width)
        if wrapped is None or len(wrapped) > max_lines:
            continue
        boxes = [draw.textbbox((0,0), item, font=font, anchor="lt") for item in wrapped]
        ascent = max(item[3]-item[1] for item in boxes)
        step = max(ascent, round(1.22*size))
        total = ascent+step*(len(wrapped)-1)
        if total > height:
            continue
        for line_no,(item,box) in enumerate(zip(wrapped, boxes)):
            x0=x + (width-(box[2]-box[0]))//2 if centered else x
            draw.text((x0-box[0], y+line_no*step-box[1]), item, font=font, fill=fill, anchor="lt")
        return
    raise ValueError("Authored editorial cover text does not fit its type area.")


def _plate(draw, w, h):
    # Original flat ‘ink terraces’; the vectors use normalized plate geometry, not stock art.
    left, top, width, height = round(.14*w), round(.32*h), round(.72*w), round(.45*h)
    def p(u,v):
        return left+round(width*u), top+round(height*v)
    draw.rectangle((*p(0,0),*p(1,1)), fill=(230,223,206), outline=RULE, width=max(1,w//400))
    draw.ellipse((*p(.61,.13),*p(.79,.33)), fill=(177,153,103))
    for points,color in (
        (((.015,.75),(.19,.46),(.39,.67),(.55,.36),(.75,.62),(.985,.55),(.985,.985),(.015,.985)), (158,159,143)),
        (((.015,.84),(.28,.69),(.52,.81),(.65,.62),(.81,.77),(.985,.69),(.985,.985),(.015,.985)), (111,126,114)),
        (((.015,.88),(.27,.91),(.50,.79),(.76,.90),(.985,.80),(.985,.985),(.015,.985)), (62,80,72)),
    ):
        draw.polygon([p(u,v) for u,v in points],fill=color)
    draw.line((p(.08,.93), p(.35,.93)),fill=(198,187,155),width=max(1,w//320))
    draw.line((p(.67,.91),p(.89,.91)),fill=(198,187,155),width=max(1,w//480))


def render_editorial_cover(title, author, subtitle, *, style, width, height, load_font):
    """Return a deterministic RGB cover; only draw source-supplied text."""
    for value, limit in ((title,96),(author,64),(subtitle,120)):
        if (not isinstance(value,str) or len(value)>limit
                or any((ord(c)<32 and c!="\n") or 0xD800<=ord(c)<=0xDFFF for c in value)):
            raise ValueError("Editorial cover text exceeds its authored character limits.")
        if value and (not value.strip() or any(not line.strip() for line in value.split("\n"))):
            raise ValueError("Editorial cover lines cannot be blank.")
    if not title or style not in EDITORIAL_STYLES or not (
        type(width) is int and type(height) is int and 320<=width<=2400 and 480<=height<=3840
        and width*height<=8_000_000 and .48<=width/height<=.8
    ):
        raise ValueError("Editorial cover needs a nonempty title and a supported portrait size.")
    image=Image.new("RGB",(width,height),PAPER)
    draw=ImageDraw.Draw(image)
    def paint(text, region, initial, minimum, *, center=False, kind="regular", fill=SUB, lines=2):
        _paint(draw,load_font,text,region=(round(region[0]*width),round(region[1]*height),
               round(region[2]*width),round(region[3]*height)),start_size=round(initial*width),
               min_size=round(minimum*width),kind=kind,fill=fill,centered=center,max_lines=lines)
    def rule(ax,ay,bx,by):
        draw.line(((round(width*ax),round(height*ay)),(round(width*bx),round(height*by))),
                  fill=RULE,width=max(1,round(width*.002)))
    if style=="folio":
        rule(.135,.205,.265,.205)
        rule(.10,.275,.10,.64)
        paint(title,(.15,.28,.71,.27),.139,.048,kind="serif",fill=INK,lines=4)
        paint(subtitle,(.153,.575,.70,.075),.046,.024)
        paint(author,(.153,.68 if subtitle else .60,.70,.085),.042,.024)
        rule(.15,.86,.86,.86)
    else:
        paint(title,(.14,.10,.72,.145),.092,.035,kind="serif",fill=INK,center=True,lines=3)
        paint(subtitle,(.15,.252,.70,.055),.039,.021,center=True)
        _plate(draw,width,height)
        paint(author,(.15,.828,.70,.085),.040,.022,center=True)
        rule(.365,.915,.635,.915)
    return image
