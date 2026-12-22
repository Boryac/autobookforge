"""Read-only consistency check for an exact interior PDF and canonical cover-wrap SVG."""
from __future__ import annotations

import argparse
from base64 import b64decode
from binascii import Error as Base64Error
from decimal import Decimal
from hashlib import sha256
import json
from pathlib import Path
import re

from archive_epub_delivery import _digest, _local
from check_pdf_print_geometry import inspect_pdf
from check_publisher_asset import unique_fields
from prepare_cover_wrap import MAX_PNG_BYTES, MAX_TOTAL_PNG, _decode_cover, _dimensions, _number, _svg
from prepare_registered_figure import read_regular

_FORMAT = "autobookforge.print-handoff-consistency.v1"
_WRAP_OUTPUTS = {"wrap-art.svg":False,"wrap-check.svg":True}
_KEYS = {"schema","recorded_intended_use","units","trim","spine","bleed","canvas","panel_order","fit",
         "bleed_content","front","back","outputs","publication_approved","printer_profile"}
_IMAGE = re.compile(br'xlink:href="data:image/png;base64,([A-Za-z0-9+/]+={0,2})"')


def _hold(reason, **details):
    return {"schema":_FORMAT,"status":"hold","reason":reason,"print_certified":False,**details}


def _pin(path,limit,expected):
    _digest(expected)
    raw=read_regular(_local(path),limit)
    if sha256(raw).hexdigest()!=expected:
        raise ValueError("Exact selected file receipt mismatch.")
    return raw


def _records(receipt):
    rows=receipt["outputs"]
    if not isinstance(rows,list) or len(rows)!=2:
        raise ValueError("Incomplete unsigned wrap receipt.")
    outputs={}
    for row in rows:
        if (not isinstance(row,dict) or row.keys()!={"file","sha256","guides"} or
                not isinstance(row["file"],str) or row["file"] not in _WRAP_OUTPUTS or
                row["file"] in outputs or row["guides"] is not _WRAP_OUTPUTS[row["file"]] or
                not isinstance(row["sha256"],str)):
            raise ValueError("Unsupported wrap output records.")
        outputs[row["file"]]=_digest(row["sha256"])
    return outputs


def _cover(wrap, raw, receipt, wrap_sha, cover_min_ppi):
    if (not isinstance(receipt,dict) or receipt.keys()!=_KEYS
            or receipt["schema"]!="autobookforge.cover-wrap-proof.v1" or receipt["units"]!="mm"
            or receipt["panel_order"]!=["back","spine","front"] or receipt["fit"]!="contain-inside-trim"
            or receipt["bleed_content"]!="neutral-background-only"
            or receipt["publication_approved"] is not False or receipt["printer_profile"] is not None
            or not isinstance(receipt["trim"],list) or len(receipt["trim"])!=2):
        raise ValueError("Unsupported unsigned cover wrap receipt.")
    outputs=_records(receipt)
    if wrap.name not in outputs or outputs[wrap.name]!=wrap_sha:
        raise ValueError("Selected SVG is not its recorded wrap output.")
    geometry=_dimensions(*receipt["trim"],receipt["spine"],receipt["bleed"])
    w,h,spine,bleed=geometry
    canvas=[_number(2*w+spine+2*bleed),_number(h+2*bleed)]
    if receipt["canvas"]!=canvas:
        raise ValueError("Cover canvas arithmetic differs.")
    # Use no SVG parser, external resources or rendering. Only bytes identical
    # to the exporter for the pinned allowed PNGs and geometry can pass.
    roles=[role for role in ("back","front") if receipt[role] is not None]
    matches=list(_IMAGE.finditer(raw))
    if not roles or roles[-1]!="front" or len(matches)!=len(roles):
        raise ValueError("Unexpected SVG cover panel count.")
    art,artwork,panels_held={},{},[]
    for role,match in zip(roles,matches):
        record=receipt[role]
        if not isinstance(record,dict) or record.keys()!={"filename","sha256","pixels"} or not isinstance(record["sha256"],str):
            raise ValueError("Invalid PNG pin in wrap receipt.")
        uri=match.group(1)
        if len(uri)>((MAX_PNG_BYTES+2)//3)*4:
            raise ValueError("Embedded PNG exceeds proof bound.")
        try:
            data=b64decode(uri,validate=True)
        except Base64Error as error:
            raise ValueError("Embedded PNG bytes are malformed.") from error
        if (not data.startswith(b"\x89PNG\r\n\x1a\n") or len(data)>MAX_PNG_BYTES
                or sha256(data).hexdigest()!=_digest(record["sha256"])):
            raise ValueError("Embedded PNG does not match its receipt.")
        pixels=record["pixels"]
        if (not isinstance(pixels,list) or len(pixels)!=2 or any(type(n) is not int for n in pixels)
                or pixels!=list(_decode_cover(data))):
            raise ValueError("Embedded PNG pixel dimensions differ from its receipt.")
        px_w,px_h=pixels
        if w*px_h <= h*px_w:
            placed_w,placed_h=w,w*px_h/px_w
        else:
            placed_w,placed_h=h*px_w/px_h,h
        mm_per_inch=Decimal("25.4")
        ppi=max(px_w*mm_per_inch/w,px_h*mm_per_inch/h)
        rounded=lambda value:_number(value.quantize(Decimal("0.001")))
        artwork[role]={"sha256":record["sha256"],"pixels":pixels,
                       "inside_trim_mm":[rounded(placed_w),rounded(placed_h)],
                       "inset_from_panel_trim_mm":[rounded((w-placed_w)/2),rounded((h-placed_h)/2)],
                       "effective_ppi":f"{ppi:.2f}"}
        if (cover_min_ppi is not None and px_w*mm_per_inch < w*cover_min_ppi
                and px_h*mm_per_inch < h*cover_min_ppi):
            panels_held.append(role)
        art[role]=data
    if sum(map(len,art.values()))>MAX_TOTAL_PNG or raw!=_svg(*geometry,art["front"],art.get("back"),_WRAP_OUTPUTS[wrap.name]):
        raise ValueError("SVG is not the exact supported cover-wrap geometry.")
    return {"trim_mm":[_number(w),_number(h)],"spine_mm":_number(spine),"bleed_mm":_number(bleed),
            "canvas_mm":canvas,"panel_order":["back","spine","front"],"has_back_art":"back" in art,
            "nonprinting_guides":_WRAP_OUTPUTS[wrap.name],"bleed_content":"neutral-background-only",
            "artwork":artwork}, panels_held


def check_handoff(pdf,wrap,wrap_receipt,*,pdf_sha,wrap_sha,receipt_sha,width,height,spine,cover_bleed,interior_bleed,
                  page_count,selected_front_sha=None,cover_min_ppi=None):
    try:
        if type(page_count) is not int or not 1<=page_count<=500:
            return _hold("unsupported_page_count")
        expected=tuple(map(_number,_dimensions(width,height,spine,cover_bleed)))
    except ValueError:
        return _hold("unsupported_declared_geometry")
    try:
        if selected_front_sha is not None:
            if not isinstance(selected_front_sha,str):
                raise ValueError("Expected a selected front SHA-256 string.")
            _digest(selected_front_sha)
        if cover_min_ppi is not None and (type(cover_min_ppi) is not int or not 1<=cover_min_ppi<=2400):
            raise ValueError("Expected a minimum cover PPI between 1 and 2400.")
    except ValueError:
        return _hold("unsupported_cover_art_criteria")
    try:
        if wrap.suffix.lower()!=".svg" or wrap_receipt.suffix.lower()!=".json":
            return _hold("unsupported_wrap_paths")
        receipt_data=_pin(wrap_receipt,16*1024,receipt_sha)
        svg_data=_pin(wrap,8*1024*1024+8192,wrap_sha)
    except (OSError,ValueError):
        return _hold("wrap_or_receipt_missing_or_stale")
    try:
        receipt=json.loads(receipt_data.decode("utf-8"),object_pairs_hook=unique_fields)
        cover,panels_held=_cover(wrap,svg_data,receipt,wrap_sha,cover_min_ppi)
    except (ValueError,RecursionError):
        return _hold("unsupported_wrap_or_receipt_geometry")
    exact_cover=(*cover["trim_mm"],cover["spine_mm"],cover["bleed_mm"])
    if exact_cover!=expected:
        return _hold("cover_geometry_differs",cover=cover)
    if selected_front_sha is not None and cover["artwork"]["front"]["sha256"]!=selected_front_sha:
        return _hold("selected_front_art_differs",cover=cover,selected_front_sha256=selected_front_sha)
    if panels_held:
        return _hold("cover_art_below_minimum_ppi",cover=cover,minimum_cover_ppi=cover_min_ppi,
                     panels_held=panels_held)
    try:
        interior=inspect_pdf(pdf,pdf_sha,width,height,interior_bleed)
    except (ValueError,OSError):
        return _hold("interior_missing_stale_or_unsupported",cover=cover)
    details={"interior_sha256":pdf_sha,"wrap_svg_sha256":wrap_sha,"wrap_receipt_sha256":receipt_sha,
             "page_count":interior["page_count"],"expected_page_count":page_count,
             "interior_minimum_bleed_mm":_number(Decimal(interior_bleed)),"tolerance_interior_pt":interior["tolerance_pt"],
             "cover":cover,"selected_front_sha256":selected_front_sha,"minimum_cover_ppi":cover_min_ppi}
    if interior["status"]!="match":
        return _hold("interior_geometry_held",**details,
                     interior_pages_held=[page["page"] for page in interior["pages"] if page["state"]!="match"])
    if interior["page_count"]!=page_count:
        return _hold("interior_page_count_differs",**details)
    return {"schema":_FORMAT,"status":"match","print_certified":False,"spine_computed_from_pages":False,**details}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pdf",type=Path)
    parser.add_argument("wrap",type=Path)
    parser.add_argument("wrap_receipt",type=Path)
    for name in ("pdf-sha","wrap-sha","receipt-sha","width","height","spine","cover-bleed","interior-bleed"):
        parser.add_argument("--"+name,required=True)
    parser.add_argument("--page-count",required=True,type=int)
    parser.add_argument("--selected-front-sha", help="independent SHA-256 of the selected front PNG")
    parser.add_argument("--cover-min-ppi", type=int, help="hold any embedded panel below this effective PPI")
    report=check_handoff(**vars(parser.parse_args()))
    print(json.dumps(report))
    return 0 if report["status"]=="match" else 1


if __name__=="__main__":
    raise SystemExit(main())
