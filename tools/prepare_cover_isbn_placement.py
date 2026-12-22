"""Place one supplied ISBN-13 EAN symbol into an explicit blank back-cover box."""
from __future__ import annotations

import argparse
from base64 import b64encode
from decimal import Decimal as D, ROUND_CEILING, ROUND_FLOOR
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path

from PIL import Image

from archive_epub_delivery import _write_new
from autobookforge.api.artifact_isbn import isbn13
from prepare_cover_wrap import _cover, _measure

_SCHEMA = "autobookforge.author-cover-isbn-placement.v1"
_MAX_ART = 8 * 1024 * 1024
_X = D(".33")
_WIDTH = D("37.29")
_HEIGHT = D("25.93")
_BAR_HEIGHT = D("22.85")
_EXTENDED_GUARDS = frozenset((0, 2, 46, 48, 92, 94))

# EAN-13 GS1 sets A/B/C; B is reverse(C), C is complement(A).
_A = ("0001101", "0011001", "0010011", "0111101", "0100011",
      "0110001", "0101111", "0111011", "0110111", "0001011")
_C = tuple(bits.translate(str.maketrans("01", "10")) for bits in _A)
_B = tuple(bits[::-1] for bits in _C)
_PARITY = ("AAAAAA", "AABABB", "AABBAB", "AABBBA", "ABAABB",
           "ABBAAB", "ABBBAA", "ABABAB", "ABABBA", "ABBABA")


def _symbol(digits: str) -> str:
    parity = _PARITY[int(digits[0])]
    left = "".join((_A if set_id=="A" else _B)[int(digit)]
                   for set_id,digit in zip(parity,digits[1:7],strict=True))
    right = "".join(_C[int(digit)] for digit in digits[7:])
    return "101" + left + "01010" + right + "101"


def _num(value: D) -> str:
    return format(value.normalize(), "f")


def _sha(blob: bytes) -> str:
    return sha256(blob).hexdigest()


def _svg(source: bytes, plan: dict, modules: str) -> bytes:
    w,h = plan["back_trim_mm"]
    x,y = plan["symbol_origin_mm"]
    # Barcode coordinates are in nominal module units. Only the human-readable
    # proof line uses text; scanner evidence applies to the actual bar geometry.
    graphics = [
        '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" '
        f'width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}">',
        '<title>Back-cover ISBN placement proof (not for commercial reproduction)</title>',
        f'<image x="0" y="0" width="{w}" height="{h}" xlink:href="data:image/png;base64,{b64encode(source).decode("ascii")}" />',
        f'<g id="ean13-proof" transform="translate({x} {y}) scale({_num(_X)})">'
        f'<rect x="0" y="0" width="113" height="{_num(_HEIGHT/_X)}" fill="#fff" />'
        '<g id="ean13-bars" fill="#000" shape-rendering="crispEdges">',
    ]
    for i,bit in enumerate(modules):
        if bit=="1":
            height = _BAR_HEIGHT / _X + (5 if i in _EXTENDED_GUARDS else 0)
            graphics.append(f'<rect x="{i+11}" y="0" width="1" height="{_num(height)}" />')
    graphics.append("</g>")
    centers = (D("5.5"), *(D("17.5")+7*i for i in range(6)), *(D("64.5")+7*i for i in range(6)))
    for x,digit in zip(centers,plan["isbn13"],strict=True):
        graphics.append(
            f'<text x="{_num(x)}" y="77" text-anchor="middle" font-family="monospace" '
            f'font-size="8" fill="#000">{digit}</text>'
        )
    graphics.extend(("</g>","</svg>"))
    return ("\n".join(graphics)+"\n").encode("ascii")


def place_isbn(source: Path, source_sha: str, isbn: str, width_mm: str, height_mm: str,
               x_mm: str, y_mm: str, safe_mm: str, *, output: Path | None=None, accept: str | None=None) -> dict:
    digits = isbn13(isbn)
    if digits.startswith("9790"):
        raise ValueError("The 979-0 group is ISMN, not ISBN.")
    w = _measure(width_mm,"38","500","back trim width")
    h = _measure(height_mm,"50","600","back trim height")
    x = _measure(x_mm,"0","500","symbol X")
    y = _measure(y_mm,"0","600","symbol Y")
    safe = _measure(safe_mm,"3","30","author-declared safe inset")
    if x<safe or y<safe or x+_WIDTH>w-safe or y+_HEIGHT>h-safe:
        raise ValueError("Barcode box is outside the author-declared trim-safe inset.")
    raw,info = _cover(source,source_sha,limit=_MAX_ART)
    px,py = info["pixels"]
    if w*py != h*px:
        raise ValueError("Back-cover pixel aspect must exactly match trim; no distortion.")
    left,top,right,bottom = [
        int(edge.to_integral_value(rounding=rounding))
        for edge,rounding in ((x*px/w,ROUND_FLOOR),(y*py/h,ROUND_FLOOR),
                              ((x+_WIDTH)*px/w,ROUND_CEILING),((y+_HEIGHT)*py/h,ROUND_CEILING))
    ]
    with Image.open(BytesIO(raw),formats=("PNG",)) as image:
        if image.crop((left,top,right,bottom)).convert("RGBA").getextrema() != ((255,255),)*4:
            raise ValueError("Reserved back-cover box must already be wholly opaque white.")
    bits = _symbol(digits)
    plan = {
        "schema":_SCHEMA,"source_sha256":source_sha,"source_bytes":len(raw),"source_pixels":[px,py],
        "isbn13":digits,"ean13_modules":len(bits),"modules_sha256":_sha(bits.encode("ascii")),
        "quiet_zone_modules":[11,7],"module_width_mm":_num(_X),
        "symbol_mm":[_num(_WIDTH),_num(_HEIGHT)],"back_trim_mm":[_num(w),_num(h)],
        "symbol_origin_mm":[_num(x),_num(y)],"safe_inset_mm":_num(safe),
        "reserved_source_box_px":[left,top,right,bottom],"opaque_white_under_symbol":True,
        "isbn_assignment_verified":False,"scan_certified":False,"print_certified":False,
    }
    pin = _sha(json.dumps(plan,sort_keys=True,separators=(",",":")).encode("ascii"))
    if output is None:
        if accept is not None:
            raise ValueError("An acceptance pin requires a new local SVG destination.")
        return {**plan,"accept":pin,"state":"preview"}
    if pin != accept:
        raise ValueError("Chosen ISBN, cover source or placement changed; preview again.")
    svg = _svg(raw,plan,bits)
    _write_new(output,".svg",lambda stage: stage.write_bytes(svg))
    return {**plan,"accept":pin,"state":"written","output_bytes":len(svg),"output_sha256":_sha(svg)}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("back_png",type=Path)
    for flag in ("sha256","isbn","width-mm","height-mm","x-mm","y-mm","safe-mm"):
        parser.add_argument("--"+flag,required=True)
    parser.add_argument("--output",type=Path)
    parser.add_argument("--accept")
    args=parser.parse_args()
    try:
        result=place_isbn(args.back_png,args.sha256,args.isbn,args.width_mm,args.height_mm,
                          args.x_mm,args.y_mm,args.safe_mm,output=args.output,accept=args.accept)
    except (OSError,ValueError,RuntimeError) as exc:
        parser.exit(2,f"No cover ISBN proof: {exc}\n")
    print(json.dumps(result,indent=2))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
