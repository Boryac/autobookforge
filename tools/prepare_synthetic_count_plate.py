"""Render a bounded teaching chart from exact author-declared synthetic counts."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont
from check_asset_print_quality import _safe_local
from check_publisher_asset import unique_fields
from editorial_proposal import write_new
from prepare_registered_figure import DIGEST, read_regular

SCHEMA="autobookforge.synthetic-count-plate.v1"
SIZE=(900,452)
CREDIT="AutoBookForge 原创模拟数据图版"


def render(raw):
    spec=json.loads(raw.decode("utf8"),object_pairs_hook=unique_fields)
    if (not isinstance(spec,dict) or spec.keys()!={"schema","synthetic_only","rows"}
            or spec["schema"]!=SCHEMA or spec["synthetic_only"] is not True
            or not isinstance(spec["rows"],list) or not 2<=len(spec["rows"])<=6):
        raise ValueError("choose 2–6 explicitly synthetic labeled integer counts")
    seen=set()
    for row in spec["rows"]:
        if (not isinstance(row,dict) or row.keys()!={"key","count"} or not isinstance(row["key"],str)
                or len(row["key"])!=1 or row["key"] not in "ABCDEFGHIJKLMNOPQRSTUVWXYZ" or row["key"] in seen
                or type(row["count"]) is not int or not 0<=row["count"]<=12):
            raise ValueError("rows need unique visible single Latin IDs and counts from zero to twelve")
        seen.add(row["key"])
    rows=[(r["key"],r["count"]) for r in spec["rows"]]
    with Image.new("RGB",SIZE,"#f1eadb") as img:
        d=ImageDraw.Draw(img)
        d.rounded_rectangle((26,28,872,426),radius=15,fill="#fbf8ee",outline="#cfc3ab",width=2)
        title,label=ImageFont.load_default(size=24),ImageFont.load_default(size=20)
        d.text((52,54),"COUNT PLATE / SYNTHETIC EXAMPLE",fill="#3f5550",font=title)
        d.line((54,94,846,94),fill="#c5b89e",width=2)
        top,spacing=113, min(63,258//len(rows))
        for i,(key,count) in enumerate(rows):
            y=top+i*spacing
            d.text((67,y+4),key,fill="#243b38",font=label)
            for j in range(12):
                x=112+59*j
                # A filled tile is one unit; empty slots retain shared zero and scale.
                color="#477c75" if j<count else "#ede7d7"
                d.rounded_rectangle((x,y,x+46,y+30),radius=4,fill=color)
                if j<count:
                    d.line((x+7,y+23,x+39,y+23),fill="#83aba0")
            d.text((830,y+6),str(count),fill="#243b38",font=label)
        d.line((54,382,846,382),fill="#c5b89e")
        d.text((54,398),"One filled tile = one count  /  Not observations or experimental results",
               fill="#41534f",font=ImageFont.load_default(size=15))
        with BytesIO() as buf:
            img.save(buf,format="PNG",compress_level=6)
            return buf.getvalue(),rows


def prepare(source,source_sha256,output):
    source,output=Path(source),Path(output)
    _safe_local(source)
    _safe_local(output)
    if (source.suffix.lower()!=".json" or output.suffix.lower()!=".png"
            or not isinstance(source_sha256,str) or not DIGEST.fullmatch(source_sha256)):
        raise ValueError("provide a local JSON source pin and new local PNG")
    raw=read_regular(source,8*1024)
    if sha256(raw).hexdigest()!=source_sha256:
        raise ValueError("synthetic source pin differs")
    png,rows=render(raw)
    write_new(output,png)
    return {"source_sha256":source_sha256,"png_sha256":sha256(png).hexdigest(),"rows":rows,
            "pixels":list(SIZE),"credit":CREDIT,"synthetic_only":True,"publication_approved":False}


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for key in ("source","source_sha256","output"):
        p.add_argument(key)
    try:
        print(json.dumps(prepare(**vars(p.parse_args()))))
    except (OSError,ValueError,RecursionError) as error:
        p.error(str(error))


if __name__=="__main__":
    main()
