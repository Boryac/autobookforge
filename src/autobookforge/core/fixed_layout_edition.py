"""A local, explicit fixed-layout EPUB candidate with whole images and live captions."""
from dataclasses import dataclass
from hashlib import sha256
from html import escape
from io import BytesIO
import json
import os
from pathlib import Path
import re
from tempfile import TemporaryDirectory
from uuid import NAMESPACE_URL, uuid5
from unicodedata import category

from ebooklib import epub
from PIL import Image

from .chapter_figure import _PNG_NAME, _check_pin, _read_local_file, _text
from .epub_builder import check_epub_structure

_LANGUAGE = re.compile(r"[A-Za-z]{2,3}(?:-[A-Za-z]{4})?(?:-[A-Za-z]{2}|-[0-9]{3})?", re.ASCII)
_DIGEST = re.compile(r"[0-9a-f]{64}", re.ASCII)
_RENDITION_NS = "http://www.idpf.org/vocab/rendition/#"
_IMAGE_BYTES = 4*1024*1024
_TOTAL_BYTES = 12*1024*1024
_TOTAL_PIXELS = 24_000_000
_CSS_PATH = "fixed-layout.css"
_BASE_CSS = """
html, body { margin: 0; padding: 0; }
.abf-fixed-page { position: relative; margin: 0; padding: 0; background: white; color: #171717; }
.abf-fixed-page figure { margin: 0; }
.abf-fixed-page img { position: absolute; display: block; object-fit: contain; }
.abf-fixed-page figcaption { position: absolute; box-sizing: border-box; padding: 8px;
  font-size: 16px; line-height: 24px; overflow-wrap: anywhere; }
"""


_ZONE_CSS = """
.abf-fixed-reading-zone { position: absolute; box-sizing: border-box; padding: 8px;
  font-size: 16px; line-height: 24px; overflow-wrap: anywhere; }
.abf-fixed-reading-zone h2 { font-size: 14px; font-weight: 600; color: #365849;
  margin: 0 0 4px; line-height: 20px; }
.abf-fixed-reading-zone p { margin: 0; }
.abf-fixed-zone-child { font-size: 20px; }
.abf-fixed-zone-parent { border-inline-start: 1px solid #647b6b; background: #f2f4ef; }
.abf-fixed-with-ruby p { line-height: 32px; }
.abf-fixed-with-ruby ruby { ruby-position: over; ruby-align: center; padding-inline: 1px; }
.abf-fixed-with-ruby rt { font-size: .55em; line-height: 1.2; letter-spacing: .02em; }
"""


@dataclass(frozen=True)
class Box:
    x: int
    y: int
    width: int
    height: int


@dataclass(frozen=True)
class RubySpan:
    start: int
    base: str
    reading: str


@dataclass(frozen=True)
class ReadingZone:
    box: Box
    text: str
    ruby: tuple[RubySpan,...] = ()


@dataclass(frozen=True)
class Page:
    label: str
    width: int
    height: int
    picture: Box
    caption_box: Box
    alt: str
    caption: str
    png: bytes
    intrinsic_width: int
    zones: tuple[ReadingZone, ReadingZone] | None = None


def _local(path: str | Path, suffix: str) -> Path:
    path=Path(path)
    if path.as_posix().startswith("//") or path.suffix.lower()!=suffix:
        raise ValueError(f"Fixed layout needs a local {suffix} path.")
    return path


def _box(data: dict, width: int, height: int) -> Box:
    if (not isinstance(data,dict) or data.keys()!={"x","y","width","height"}
            or any(type(x) is not int for x in data.values())):
        raise ValueError("Page boxes require integer x, y, width and height.")
    box=Box(**data)
    if (box.x<0 or box.y<0 or min(box.width,box.height)<32
            or box.x+box.width>width or box.y+box.height>height):
        raise ValueError("Page box is outside the authored viewport.")
    return box


def _ruby_spans(text, raw):
    if not isinstance(raw,list) or not 1<=len(raw)<=8:
        raise ValueError("Child ruby requires 1–8 explicit authored spans.")
    spans=[]
    prior=0
    for row in raw:
        if (not isinstance(row,dict) or row.keys()!={"start","base","reading"}
                or type(row["start"]) is not int or row["start"]<prior
                or not isinstance(row["base"],str) or not 1<=len(row["base"])<=12
                or not isinstance(row["reading"],str) or not 1<=len(row["reading"])<=40
                or row["base"].strip()!=row["base"] or row["reading"].strip()!=row["reading"]
                or any(category(c) in {"Cc","Cf","Cs","Zl","Zp"} or c in "<>"
                       for c in row["base"]+row["reading"])
                or text[row["start"]:row["start"]+len(row["base"])]!=row["base"]):
            raise ValueError("Ruby requires ordered nonoverlapping exact base spans and authored short reading.")
        spans.append(RubySpan(**row))
        prior=row["start"]+len(row["base"])
    return tuple(spans)


def _reading_markup(zone):
    if not zone.ruby:
        return escape(zone.text)
    parts=[]
    last=0
    for span in zone.ruby:
        parts.append(escape(zone.text[last:span.start]))
        parts.append(f'<ruby>{escape(span.base)}<rp>(</rp><rt>{escape(span.reading)}</rt><rp>)</rp></ruby>')
        last=span.start+len(span.base)
    parts.append(escape(zone.text[last:]))
    return "".join(parts)


def _reading_zones(data: dict, width: int, height: int, caption: Box) -> tuple[ReadingZone, ReadingZone]:
    if not isinstance(data,dict) or data.keys()!={"child","parent"}:
        raise ValueError("Reading zones need both child and parent entries.")
    zones=[]
    for role in ("child","parent"):
        entry=data[role]
        required={"box","text"}
        if not isinstance(entry,dict) or entry.keys() not in ((required,required|{"ruby"}) if role=="child" else (required,)):
            raise ValueError("Each reading zone needs a box and live text.")
        box=_box(entry["box"],width,height)
        if box.y<caption.y+caption.height or box.width<120 or box.height<72:
            raise ValueError("Reading zones must be below the caption with room for a heading and text.")
        text=entry["text"]
        _text(text,f"{role} reading zone")
        ruby=_ruby_spans(text,entry["ruby"]) if "ruby" in entry else ()
        measure=len(text)+sum(max(0,(len(span.reading)+1)//2-len(span.base)) for span in ruby)
        text_capacity=min(300,((box.width-18)//24)*((box.height-40)//(32 if ruby else 24)))
        if len(text.splitlines())!=1 or measure>text_capacity:
            raise ValueError("Reading zone text exceeds the conservative box capacity.")
        zones.append(ReadingZone(box,text,ruby))
    child,parent=zones
    a,b=child.box,parent.box
    if (a.y,a.x)>=(b.y,b.x):
        raise ValueError("Child reading zone must precede the parent zone in visual reading order.")
    if a.x<b.x+b.width and b.x<a.x+a.width and a.y<b.y+b.height and b.y<a.y+a.height:
        raise ValueError("Reading zone boxes cannot overlap.")
    return child,parent


def _pinned_png(data: bytes, digest: str, remaining: int) -> tuple[int,int]:
    _check_pin(data,digest)
    try:
        with Image.open(BytesIO(data),formats=("PNG",)) as image:
            width,height=image.size
            if (max(width,height)>8192 or width*height>min(12_000_000,remaining)
                    or getattr(image,"is_animated",False) or image.get_format_mimetype()=="image/apng"):
                raise ValueError("Fixed layout figure must be a bounded static PNG.")
            image.verify()
        with Image.open(BytesIO(data),formats=("PNG",)) as image:
            image.load()
    except (OSError,SyntaxError,Image.DecompressionBombError) as exc:
        raise ValueError("Invalid fixed layout PNG.") from exc
    return width,width*height


def _parse(path: Path) -> tuple[str,str,list[Page],str]:
    def unique(pairs):
        fields={}
        for key,value in pairs:
            if key in fields:
                raise ValueError("Duplicate fixed layout manifest field.")
            fields[key]=value
        return fields

    raw=_read_local_file(path,24*1024)
    try:
        data=json.loads(raw.decode("utf-8"),object_pairs_hook=unique)
    except (UnicodeDecodeError,json.JSONDecodeError,RecursionError) as exc:
        raise ValueError("Invalid UTF-8 fixed layout manifest.") from exc
    if (not isinstance(data,dict) or data.keys()!={"title","language","pages"}
            or not isinstance(data["language"],str) or not _LANGUAGE.fullmatch(data["language"])
            or not isinstance(data["pages"],list) or not 1<=len(data["pages"])<=4):
        raise ValueError("Fixed layout requires an authored title, language and one to four pages.")
    _text(data["title"],"book title")
    if len(data["title"])>160 or len(data["title"].splitlines())!=1:
        raise ValueError("Fixed layout title must be one bounded line.")
    pages=[]
    total=0
    pixels=0
    labels=set()
    expected={"label","width","height","image_box","caption_box","png","sha256","alt","caption"}
    for p in data["pages"]:
        if not isinstance(p,dict) or p.keys() not in (expected,expected | {"reading_zones"}):
            raise ValueError("Fixed layout page fields must match the manifest schema.")
        w,h=p["width"],p["height"]
        if type(w) is not int or type(h) is not int or not 240<=w<=2048 or not 240<=h<=2048:
            raise ValueError("Fixed layout viewport must be 240 to 2048 integer pixels per side.")
        picture,cbox=_box(p["image_box"],w,h),_box(p["caption_box"],w,h)
        if cbox.y<picture.y+picture.height or cbox.width<96 or cbox.height<48:
            raise ValueError("Caption box must be below the image and leave room for live text.")
        zones=_reading_zones(p["reading_zones"],w,h,cbox) if "reading_zones" in p else None
        _text(p["label"],"page label")
        _text(p["alt"],"image alt")
        _text(p["caption"],"page caption")
        if any(len(p[k].splitlines())!=1 for k in ("label","alt","caption")):
            raise ValueError("Fixed layout text fields must be one authored line each.")
        if p["label"] in labels or len(p["label"])>100:
            raise ValueError("Fixed layout page labels must be distinct and bounded.")
        if len(p["caption"])>min(300, ((cbox.width-16)//24)*((cbox.height-16)//24)):
            raise ValueError("Caption exceeds the conservative text capacity of its box.")
        if (not isinstance(p["png"],str) or not _PNG_NAME.fullmatch(p["png"])
                or not isinstance(p["sha256"],str) or not _DIGEST.fullmatch(p["sha256"])):
            raise ValueError("Fixed layout needs an adjacent PNG filename and pinned SHA-256.")
        blob=_read_local_file(path.parent/p["png"],min(_IMAGE_BYTES,_TOTAL_BYTES-total))
        total+=len(blob)
        intrinsic,area=_pinned_png(blob,p["sha256"],_TOTAL_PIXELS-pixels)
        pixels+=area
        labels.add(p["label"])
        pages.append(Page(p["label"],w,h,picture,cbox,p["alt"],p["caption"],blob,intrinsic,zones))
    return data["title"],data["language"],pages,sha256(raw).hexdigest()


def _css_box(box: Box) -> str:
    return f"left:{box.x}px;top:{box.y}px;width:{box.width}px;height:{box.height}px;"


def build_fixed_layout_edition(manifest: str | Path, output: str | Path) -> Path:
    """Validate exact bounds and readable document order, then publish a fresh local EPUB."""
    target=_local(output,".epub")
    if os.path.lexists(target):
        raise FileExistsError("Existing fixed layout EPUB was not replaced.")
    title,language,pages,digest=_parse(_local(manifest,".json"))
    book=epub.EpubBook()
    book.set_identifier("urn:uuid:"+str(uuid5(NAMESPACE_URL,"AutoBookForge/FXL/"+digest)))
    book.set_title(title)
    book.set_language(language)
    book.add_prefix("rendition",_RENDITION_NS)
    book.add_metadata(None,"meta","pre-paginated",{"property":"rendition:layout"})
    book.add_metadata(None,"meta","none",{"property":"rendition:spread"})
    css=[_BASE_CSS]
    if any(page.zones is not None for page in pages):
        css.append(_ZONE_CSS)
    spine=[]
    for i,p in enumerate(pages,1):
        key=f"{i:03d}"
        selector=f"abf-fixed-page-{key}"
        image_path=f"images/fixed-page-{key}.png"
        book.add_item(epub.EpubItem(uid=f"fixed-image-{key}",file_name=image_path,media_type="image/png",content=p.png))
        item=epub.EpubHtml(uid=f"fixed-page-{key}",file_name=f"chap_{i-1:04d}.xhtml",title=p.label,lang=language)
        item.add_meta(name="viewport",content=f"width={p.width},height={p.height}")
        item.add_link(href=_CSS_PATH,rel="stylesheet",type="text/css")
        zones_markup=""
        if p.zones is not None:
            for role,label,zone in zip(("child","parent"),("一起读","给家长"),p.zones,strict=True):
                zone_class=f"abf-fixed-zone-{role}"
                zone_id=f"abf-fxl-{key}-{role}"
                ruby_class=" abf-fixed-with-ruby" if zone.ruby else ""
                zones_markup+=(f'<section class="abf-fixed-reading-zone {zone_class}{ruby_class}" aria-labelledby="{zone_id}">'
                               f'<h2 id="{zone_id}">{label}</h2><p>{_reading_markup(zone)}</p></section>')
                css.append(f".{selector} .{zone_class} {{{_css_box(zone.box)}}}")
        item.content=(f'<main class="abf-fixed-page {selector}" aria-label="{escape(p.label,quote=True)}"><figure>'
                      f'<img src="{image_path}" width="{min(216,p.intrinsic_width,p.picture.width)}" alt="{escape(p.alt,quote=True)}" />'
                      f'<figcaption>{escape(p.caption)}</figcaption></figure>{zones_markup}</main>')
        book.add_item(item)
        spine.append(item)
        css.append(f".{selector} {{width:{p.width}px;height:{p.height}px;}}"
                   f".{selector} img {{{_css_box(p.picture)}}}"
                   f".{selector} figcaption {{{_css_box(p.caption_box)}}}")
    book.add_item(epub.EpubItem(uid="fixed-layout-css",file_name=_CSS_PATH,media_type="text/css",
                               content="".join(css).encode("utf-8")))
    book.toc=list(spine)
    book.spine=spine
    book.add_item(epub.EpubNav())
    book.add_item(epub.EpubNcx())
    with TemporaryDirectory(dir=target.parent,prefix=".abf-fxl-") as temp:
        staged=Path(temp)/"edition.epub"
        epub.write_epub(str(staged),book,{})
        if not check_epub_structure(str(staged)).get("ok"):
            raise ValueError("Fixed layout EPUB failed its local structure check.")
        os.link(staged,target)
    return target
