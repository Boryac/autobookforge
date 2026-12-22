"""Create a bounded facing-page proof PNG from an exact local PDF."""
from __future__ import annotations

import argparse
from decimal import Decimal
from hashlib import sha256
import json
import math
from pathlib import Path

from archive_epub_delivery import _digest, _write_new
from check_pdf_print_geometry import _box, _contains, _points, _snapshot

_MAX_PROOF_PIXELS = 4_000_000
_MAX_IMAGE_PIXELS = 8_000_000
_GUIDES = {"trim_rgb":[19,92,217], "bleed_rgb":[202,40,45], "binding_rgb":[22,107,65]}


def _page_geometry(doc, page):
    if page.rotation or doc.xref_get_key(page.xref,"UserUnit")[0] != "null":
        raise ValueError("Rotated pages and explicit UserUnit are unsupported.")
    boxes = {name:_box(doc,page.xref,name)[1] for name in ("MediaBox","CropBox","TrimBox","BleedBox")}
    media,crop,trim,bleed = (boxes[name] for name in ("MediaBox","CropBox","TrimBox","BleedBox"))
    if not all((media,crop,trim,bleed)) or crop != media or not _contains(crop,bleed) or not _contains(bleed,trim):
        raise ValueError("Direct local boxes and matching MediaBox/CropBox are required.")
    x0,y0,x1,y1 = map(float,crop)
    if (not all(abs(v)<=2000 for v in (x0,y0,x1,y1)) or not
            (100<=x1-x0<=1400 and 100<=y1-y0<=1500) or
            abs(page.rect.width-(x1-x0))>0.05 or abs(page.rect.height-(y1-y0))>0.05):
        raise ValueError("Page dimensions or native raster coordinates are unsupported.")
    entries = page.get_images(full=True)
    if len(entries)>24 or sum(row[2]*row[3] for row in entries)>_MAX_IMAGE_PIXELS:
        raise ValueError("Selected PDF page exceeds the named image budget.")
    return {name:[float(v) for v in box] for name,box in boxes.items()}


def _pixel_box(box,crop,dpi,ox,width,height):
    x0,y0,x1,y1 = box
    cx0,_,_,cy1 = crop
    scale = dpi/72
    return [ox+max(0,min(width-1,round((x0-cx0)*scale))),
            max(0,min(height-1,round((cy1-y1)*scale))),
            ox+max(0,min(width-1,round((x1-cx0)*scale))),
            max(0,min(height-1,round((cy1-y0)*scale)))]


def _guides(base,width,height,boxes,left_width,gap):
    def draw(x,y,color):
        if 0<=x<width and 0<=y<height:
            index=3*(y*width+x)
            base[index:index+3]=bytes(color)

    def rect(bounds,color,dashed=False):
        x0,y0,x1,y1=bounds
        for x in range(x0,x1+1):
            if not dashed or (x-x0)//5%2==0:
                draw(x,y0,color); draw(x,y1,color)
        for y in range(y0,y1+1):
            if not dashed or (y-y0)//5%2==0:
                draw(x0,y,color); draw(x1,y,color)

    for box in boxes:
        rect(box["trim_guide_px"],_GUIDES["trim_rgb"])
        rect(box["bleed_guide_px"],_GUIDES["bleed_rgb"],True)
    middle=left_width+gap//2
    for y in range(height):
        if y//6%2==0:
            draw(middle,y,_GUIDES["binding_rgb"])


def _logical_parity(left, right, page_count, binding_edge, first_pdf_page, chapter_openings):
    """Check physical sides under the author's stated PDF-sequence convention only."""
    if binding_edge is None and first_pdf_page is None and not chapter_openings:
        return None
    if binding_edge not in ("left", "right") or first_pdf_page not in ("recto", "verso"):
        raise ValueError("Parity requires an explicit binding edge and first PDF page side.")
    if (type(chapter_openings) is not tuple or len(chapter_openings) > 64
        or any(type(page) is not int or not 1 <= page <= page_count for page in chapter_openings)
        or len(set(chapter_openings)) != len(chapter_openings)):
        raise ValueError("Declare up to 64 unique chapter-opening PDF page indices within this exact edition.")

    def side(page):
        recto = (page % 2 == 1) == (first_pdf_page == "recto")
        return "recto" if recto else "verso"

    lower, upper = sorted((left, right))
    if side(lower) != "verso":
        raise ValueError("These adjacent pages are on different openings: the earlier PDF index must be verso.")
    physical = (lower, upper) if binding_edge == "left" else (upper, lower)
    if (left, right) != physical:
        raise ValueError("Selected left/right page order disagrees with the declared binding edge.")
    wrong = sorted(page for page in chapter_openings if side(page) != "recto")
    if wrong:
        raise ValueError("Declared chapter openings are verso in this PDF sequence: " + ", ".join(map(str, wrong)))
    return {
        "basis": "one-based PDF sequence; printed labels not interpreted",
        "binding_edge": binding_edge, "first_pdf_page": first_pdf_page,
        "positions": {"left":{"pdf_page":left,"side":side(left)},
                      "right":{"pdf_page":right,"side":side(right)}},
        "declared_recto_chapter_openings": sorted(chapter_openings),
    }


def render_facing(source: Path, receipt: str, left: int, right: int, dpi: int, gap_mm: str, output: Path, *,
                  binding_edge: str | None=None, first_pdf_page: str | None=None,
                  chapter_openings: tuple[int, ...]=()) -> dict:
    _digest(receipt)
    if (type(left) is not int or type(right) is not int or min(left,right)<1 or abs(right-left)!=1
            or type(dpi) is not int or not 70<=dpi<=110):
        raise ValueError("Choose adjacent pages explicitly in the desired left and right positions and a DPI of 70–110.")
    point_gap=float(_points(gap_mm,positive=True))
    if not 2<=Decimal(gap_mm)<=30:
        raise ValueError("Choose a binding gutter from 2 through 30 mm.")
    gap=round(point_gap*dpi/72)
    raw=_snapshot(source)
    if not raw.startswith(b"%PDF-") or sha256(raw).hexdigest()!=receipt:
        raise ValueError("PDF does not match its exact receipt.")
    try:
        import pymupdf as pdf
    except ImportError as error:
        raise ValueError("An existing PyMuPDF runtime is required.") from error
    try:
        with pdf.open(stream=raw,filetype="pdf") as doc:
            if (doc.needs_pass or doc.is_encrypted or doc.is_repaired or
                    not max(left,right)<=doc.page_count<=500 or doc.xref_length()>20000):
                raise ValueError("Unsupported document structure or selected page.")
            parity=_logical_parity(left,right,doc.page_count,binding_edge,first_pdf_page,chapter_openings)
            pages=[doc[i-1] for i in (left,right)]
            geometry=[_page_geometry(doc,page) for page in pages]
            estimated=[(math.ceil(page.rect.width*dpi/72)+1,math.ceil(page.rect.height*dpi/72)+1)
                       for page in pages]
            if (sum(w for w,_ in estimated)+gap)*max(h for _,h in estimated)>_MAX_PROOF_PIXELS:
                raise ValueError("This spread exceeds the proof pixel budget.")
            rasters=[page.get_pixmap(dpi=dpi,colorspace=pdf.csRGB,alpha=False,annots=False) for page in pages]
    except (RuntimeError,pdf.FileDataError) as error:
        raise ValueError("Selected PDF pages cannot be rasterized.") from error
    width=rasters[0].width+gap+rasters[1].width
    height=max(raster.height for raster in rasters)
    if width*height>_MAX_PROOF_PIXELS:
        raise ValueError("This spread exceeds the proof pixel budget.")
    canvas=bytearray(b"\xf1\xf1\xf1"*(width*height))
    placed=[]
    for position,(number,offset,raster,boxes) in enumerate(zip((left,right),(0,rasters[0].width+gap),rasters,geometry)):
        stride=raster.width*3
        if raster.n!=3 or raster.alpha or raster.stride!=stride:
            raise ValueError("Unsupported page raster.")
        pixels=raster.samples
        for row in range(raster.height):
            target=3*(row*width+offset)
            canvas[target:target+stride]=pixels[row*stride:(row+1)*stride]
        placed.append({"page":number,"position":"left" if position==0 else "right",
                       "page_bounds_px":[offset,0,offset+raster.width,raster.height],"boxes_pt":boxes,
                       "trim_guide_px":_pixel_box(boxes["TrimBox"],boxes["CropBox"],dpi,offset,raster.width,raster.height),
                       "bleed_guide_px":_pixel_box(boxes["BleedBox"],boxes["CropBox"],dpi,offset,raster.width,raster.height)})
    _guides(canvas,width,height,placed,rasters[0].width,gap)
    png=pdf.Pixmap(pdf.csRGB,width,height,bytes(canvas),0).tobytes("png")
    if not 0<len(png)<=12*1024*1024:
        raise ValueError("Generated proof PNG exceeds size limit.")
    _write_new(output,".png",lambda stage: stage.write_bytes(png))
    return {"schema":"autobookforge.local-pdf-facing-proof.v1","source_sha256":receipt,"source_bytes":len(raw),
            "png_sha256":sha256(png).hexdigest(),"png_bytes":len(png),"png_width":width,"png_height":height,
            "dpi":dpi,"binding_gutter_mm":gap_mm,"binding_gutter_px":gap,"binding_axis_px":rasters[0].width+gap//2,
            "geometry":placed,"guides":_GUIDES,"annotations_rendered":False,"print_certified":False,
            **({"logical_parity":parity} if parity is not None else {})}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source",type=Path)
    parser.add_argument("output",type=Path)
    parser.add_argument("--sha256",required=True)
    parser.add_argument("--left",required=True,type=int)
    parser.add_argument("--right",required=True,type=int)
    parser.add_argument("--dpi",required=True,type=int)
    parser.add_argument("--binding-gutter-mm",required=True)
    parser.add_argument("--binding-edge",choices=("left","right"),help="Explicit physical binding edge")
    parser.add_argument("--first-pdf-page",choices=("recto","verso"),help="Author-declared side of PDF index 1")
    parser.add_argument("--chapter-opening",action="append",type=int,default=[],
                        help="Verify a specific one-based PDF index opens on recto; repeat as needed")
    args=parser.parse_args()
    try:
        receipt=render_facing(args.source,args.sha256,args.left,args.right,args.dpi,args.binding_gutter_mm,args.output,
                             binding_edge=args.binding_edge,first_pdf_page=args.first_pdf_page,
                             chapter_openings=tuple(args.chapter_opening))
    except (OSError,ValueError) as error:
        parser.exit(2,f"Not generated: {getattr(error,'strerror',None) or str(error)}\n")
    print(json.dumps(receipt))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
