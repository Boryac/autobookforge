"""Render 2–4 explicit covers on one deterministic editorial grid, locally."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import re
import stat

from PIL import __version__ as PILLOW_VERSION

from autobookforge.cover.editorial_series import SIZE, Volume, plan_series, render_series_volume
from check_publisher_asset import unique_fields
from prepare_registered_figure import leaf, read_regular

SCHEMA = "autobookforge.series-cover.v1"


def prepare(manifest, output):
    manifest=Path(manifest)
    if str(manifest).startswith(("\\\\","//")) or not leaf(manifest.name) or manifest.suffix.lower()!=".json":
        raise ValueError("choose an explicit local series manifest JSON")
    directory=manifest.absolute().parent
    if any(p.is_symlink() or (getattr(p.lstat(),"st_file_attributes",0) & stat.FILE_ATTRIBUTE_REPARSE_POINT)
           for p in (directory,*directory.parents)):
        raise ValueError("series manifest folder must not use a symbolic link or reparse point")
    if not isinstance(output,str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,63}",output):
        raise ValueError("output must be a new adjacent directory name")
    destination=directory/output
    if destination.exists() or destination.is_symlink():
        raise FileExistsError(destination)
    raw=read_regular(manifest,16*1024)
    spec=json.loads(raw.decode("utf8"),object_pairs_hook=unique_fields)
    if (not isinstance(spec,dict) or spec.keys()!={"schema","style","books"} or spec["schema"]!=SCHEMA
            or spec["style"] not in ("folio","plate") or not isinstance(spec["books"],list)
            or not 2<=len(spec["books"])<=4 or any(not isinstance(row,dict)
                or row.keys()!={"title","author","volume_label"} for row in spec["books"])):
        raise ValueError("provide a style and 2–4 exact authored volume records")
    books=tuple(Volume(**row) for row in spec["books"])
    style=spec["style"]
    plan=plan_series(books,style)
    prepared=[]
    for number,volume in enumerate(books,1):
        with render_series_volume(volume,style,plan) as cover, BytesIO() as stream:
            cover.save(stream,format="PNG",compress_level=6)
            data=stream.getvalue()
        name=f"volume-{number:02d}.png"
        prepared.append((name,data,{"file":name,"sha256":sha256(data).hexdigest(),
                                   "title":volume.title,"author":volume.author,"volume_label":volume.volume_label}))
    receipt={
        "schema":"autobookforge.series-cover-receipt.v1","manifest_sha256":sha256(raw).hexdigest(),
        "style":style,"grid":"editorial-series-v1","canvas_pixels":list(SIZE),"shared_type_px":plan.sizes,
        "shared_font_faces":{role:list(font.getname()) for role,font in plan.fonts.items()},
        "renderer":"Pillow "+PILLOW_VERSION,"books":[row for _,_,row in prepared],"publication_approved":False,
    }
    destination.mkdir()
    for name,data,_ in prepared:
        with (destination/name).open("xb") as stream:
            stream.write(data)
    with (destination/"receipt.json").open("xb") as stream:
        stream.write((json.dumps(receipt,ensure_ascii=False,indent=2)+"\n").encode("utf8"))
    return receipt


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest")
    parser.add_argument("output",help="new adjacent output directory")
    args=parser.parse_args()
    try:
        print(json.dumps(prepare(**vars(args))))
    except (OSError,ValueError,RecursionError) as exc:
        parser.error(str(exc))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
