"""Check exact same-layout synthetic control and digital-trim PDFs; not prepress."""
import argparse
import hashlib
import json
from pathlib import Path

import pymupdf
from check_press_pdf import MAX_BYTES, inspect_document
from check_paired_print_receipt import read_local

PT = 72 / 25.4
TOL = .5


def _rect(rect):
    return [round(v, 3) for v in (rect.x0, rect.y0, rect.x1, rect.y1)]


def _equal(a, b):
    return len(a) == len(b) and all(abs(x-y) <= TOL for x,y in zip(a,b))


def compare(control, trim, width_mm, height_mm, inset_mm):
    if not (20 <= width_mm <= 400 and 20 <= height_mm <= 400 and 0 < inset_mm <= 10):
        raise ValueError("out-of-bounds synthetic dimensions")
    control_rows, trim_rows = inspect_document(control), inspect_document(trim)
    if len(control_rows) != len(trim_rows):
        return [{"issues":["page-count-mismatch"]}]
    width, height, inset = (x*PT for x in (width_mm,height_mm,inset_mm))
    rows=[]
    word_count=0
    for old,new,old_scan,new_scan in zip(control,trim,control_rows,trim_rows):
        issues=[]
        facts={key: new.parent.xref_get_key(new.xref,key)[0] for key in ("MediaBox","TrimBox","CropBox","BleedBox")}
        if (facts["MediaBox"]!="array" or facts["TrimBox"]!="array" or facts["BleedBox"]!="null"
                or not _equal(new.mediabox, (0,0,width+2*inset,height+2*inset))
                or not _equal(new.trimbox, (inset,inset,width+inset,height+inset))
                or not _equal(new.cropbox,new.mediabox)
                or not _equal(old.mediabox,(0,0,width,height)) or not _equal(old.cropbox,old.mediabox)):
            issues.append("unexpected-box-facts")
        aw=old.get_text("words"); bw=new.get_text("words"); word_count+=len(aw)+len(bw)
        if word_count>200_000:
            raise ValueError("synthetic word inspection limit exceeded")
        target=(inset,inset,inset,inset)
        if (len(aw)!=len(bw) or any(x[4]!=y[4] or not _equal([v-u for u,v in zip(x[:4],y[:4])],target)
                                   for x,y in zip(aw,bw))):
            issues.append("ordered-words-or-translation")
        if (old_scan["font_resources"]!=new_scan["font_resources"]
                or old_scan["font_resources_without_nonempty_embedded_stream"]!=new_scan["font_resources_without_nonempty_embedded_stream"]
                or len(old.get_images())!=len(new.get_images())):
            issues.append("resource-counts-changed")
        rows.append({"page":new.number+1,"box_key_types":facts,"media_points":_rect(new.mediabox),
                     "trim_points":_rect(new.trimbox),"crop_points":_rect(new.cropbox),"word_count":len(bw),
                     "font_resources":new_scan["font_resources"],"fonts_missing_stream":new_scan["font_resources_without_nonempty_embedded_stream"],
                     "raster_resources":len(new.get_images()),"issues":issues})
    return rows


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for k in ("control","trim"):
        parser.add_argument(k,type=Path)
        parser.add_argument(k+"_sha")
    for dim in ("width","height","inset"):
        parser.add_argument("--"+dim+"-mm",type=float,required=True)
    a=parser.parse_args()
    sources=[]
    shas={}
    for k in ("control","trim"):
        body=read_local(getattr(a,k),MAX_BYTES)
        sha=hashlib.sha256(body).hexdigest()
        if sha!=getattr(a,k+"_sha").lower() or not body.startswith(b"%PDF-"):
            parser.error("unexpected exact PDF: "+k)
        sources.append(body);shas[k]=sha
    with pymupdf.open(stream=sources[0],filetype="pdf") as c, pymupdf.open(stream=sources[1],filetype="pdf") as t:
        rows=compare(c,t,a.width_mm,a.height_mm,a.inset_mm)
    passed=not any(row["issues"] for row in rows)
    print(json.dumps({"sha256":shas,"pages":rows,"passed":passed,
          "scope":"Digital trim and synthetic translated word/resource-count checks only. No explicit BleedBox, art extension, physical print, or press clearance."},indent=2))
    return 0 if passed else 1


if __name__=="__main__":
    raise SystemExit(main())
