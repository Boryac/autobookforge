"""A fixed editorial cover system for explicitly authored series metadata."""
from dataclasses import dataclass

from PIL import Image, ImageDraw, ImageFont

from .editorial import EDITORIAL_STYLES, INK, PAPER, RULE, SUB, _face, _paint, _plate, _wrap
from .generator import load_font

SIZE = (800, 1280)


@dataclass(frozen=True)
class Volume:
    title: str
    author: str
    volume_label: str


@dataclass(frozen=True)
class SeriesPlan:
    sizes: dict[str, int]
    fonts: dict[str, ImageFont.FreeTypeFont]


# Region x/y/width/height; largest/minimum type size fraction; CJK face; alignment; max lines.
_GRIDS = {
    "folio": {
        "volume_label": ((.15,.097,.70,.074),.043,.024,"regular",False,1),
        "title": ((.15,.285,.71,.285),.126,.052,"serif",False,4),
        "author": ((.15,.662,.70,.10),.043,.024,"regular",False,2),
    },
    "plate": {
        "volume_label": ((.14,.065,.72,.065),.040,.024,"regular",True,1),
        "title": ((.14,.142,.72,.156),.077,.034,"serif",True,3),
        "author": ((.15,.828,.70,.095),.040,.023,"regular",True,2),
    },
}


def _region(fractions):
    return tuple(round(f*length) for f,length in zip(fractions, SIZE+SIZE))


def _input(books):
    if not isinstance(books, tuple) or not 2 <= len(books) <= 4 or not all(isinstance(v, Volume) for v in books):
        raise ValueError("A cover series must select 2–4 explicit volume records.")
    for v in books:
        for key, cap in (("title", 96), ("author", 64), ("volume_label", 32)):
            text = getattr(v, key)
            if (not isinstance(text,str) or not 1 <= len(text) <= cap or text.strip() != text
                    or any(not part.strip() for part in text.split("\n")) or ("\n" in text and key != "title")
                    or any((ord(c)<32 and c!="\n") or 0xD800<=ord(c)<=0xDFFF for c in text)):
                raise ValueError(f"Invalid authored {key} for series cover.")
    # Treat presentation line breaks as spacing when checking for the same book label.
    if len({" ".join(v.title.split()) for v in books}) != len(books) or len({v.volume_label for v in books}) != len(books):
        raise ValueError("Series titles and authored volume labels must each be distinct.")


def _fits(draw, text, size, font, max_lines, width, height):
    lines = _wrap(text, draw, font, width)
    if lines is None or len(lines)>max_lines:
        return False
    boxes = [draw.textbbox((0,0), item, font=font, anchor="lt") for item in lines]
    ascent = max(box[3]-box[1] for box in boxes)
    return ascent+max(ascent,round(1.22*size))*(len(lines)-1)<=height


def plan_series(books: tuple[Volume, ...], style: str) -> SeriesPlan:
    """Measure every book before any raster output and choose one shared size per role."""
    _input(books)
    if style not in EDITORIAL_STYLES:
        raise ValueError("Series cover style must be folio or plate.")
    sizes, fonts = {}, {}
    with Image.new("L",(1,1)) as proof:
        draw=ImageDraw.Draw(proof)
        for role,(region, largest, smallest, face, _, lines) in _GRIDS[style].items():
            _, _, width, height = _region(region)
            requested = [getattr(v,role) for v in books]
            for size in range(round(largest*SIZE[0]), round(smallest*SIZE[0])-1, -1):
                font = _face(load_font,size,face,"\n".join(requested))
                if all(_fits(draw,text,size,font,lines,width,height) for text in requested):
                    sizes[role], fonts[role] = size, font
                    break
            else:
                raise ValueError(f"Authored {role} cannot fit the shared series cover grid.")
    return SeriesPlan(sizes, fonts)


def render_series_volume(volume: Volume, style: str, plan: SeriesPlan) -> Image.Image:
    width,height=SIZE
    image=Image.new("RGB",SIZE,PAPER)
    draw=ImageDraw.Draw(image)
    def rule(x0,y0,x1,y1):
        draw.line(((round(x0*width),round(y0*height)),(round(x1*width),round(y1*height))),fill=RULE,width=2)
    if style=="folio":
        rule(.15,.213,.265,.213)
        rule(.10,.275,.10,.65)
        rule(.15,.868,.86,.868)
    else:
        _plate(draw,width,height)
        rule(.365,.915,.635,.915)
    for role,(region, _, _, kind, centered, lines) in _GRIDS[style].items():
        _paint(draw,lambda _size, _kind: plan.fonts[role],getattr(volume,role),region=_region(region),
               start_size=plan.sizes[role],min_size=plan.sizes[role],kind=kind,fill=INK if role=="title" else SUB,
               centered=centered,max_lines=lines)
    return image
