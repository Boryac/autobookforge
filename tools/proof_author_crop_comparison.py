"""Compare an exact existing author crop to its uncropped alternate; proof only."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont
from check_asset_print_quality import _safe_local
from check_publisher_asset import unique_fields
from prepare_asset_derivatives import MAX_FILE_BYTES, MAX_RENDER_FILE, MAX_SOURCE_PIXELS, _fit_size, _render
from prepare_registered_figure import DIGEST, KEY, leaf, read_regular

CROP_FIELDS = {"source", "source_sha256", "output", "source_size", "crop", "resize", "resize_method", "derivative_sha256"}


def _slot(draw, canvas, label, image, box, x, y, crop=None):
    w, h = box
    draw.text((x,y-20), label, fill="#292c28", font=ImageFont.load_default(size=13))
    draw.rectangle((x,y,x+w-1,y+h-1), fill="#ded9cd")
    dw, dh = _fit_size(*image.size,w,h)
    left, top = x+(w-dw)//2, y+(h-dh)//2
    with image.resize((dw,dh), Image.Resampling.LANCZOS) as miniature:
        with miniature.getchannel("A") as alpha:
            canvas.paste(miniature,(left,top),alpha)
    if crop is not None:
        a,b,c,d = crop
        # Inclusive paint outline projects the exclusive source crop rectangle.
        bounds = (left+a*dw//image.width, top+b*dh//image.height,
                  left+max(a*dw//image.width, (c*dw-1)//image.width),
                  top+max(b*dh//image.height, (d*dh-1)//image.height))
        draw.rectangle(bounds, outline="#252b27", width=3)
        draw.rectangle(bounds, outline="#efbf5b", width=1)
    return [dw,dh]


def prepare(receipt, receipt_sha256, derivative, output, *, width=320, height=220):
    receipt = Path(receipt)
    _safe_local(receipt)
    if (receipt.suffix.lower()!=".json" or not isinstance(receipt_sha256,str) or not DIGEST.fullmatch(receipt_sha256)
            or not leaf(derivative) or not derivative.lower().endswith(".png")
            or not isinstance(output,str) or not KEY.fullmatch(output)
            or type(width) is not int or not 100<=width<=460 or type(height) is not int or not 100<=height<=320):
        raise ValueError("choose an exact receipt, one derivative name, a fresh output and bounded view size")
    folder = receipt.absolute().parent
    destination = folder/output
    if destination.exists() or destination.is_symlink():
        raise FileExistsError(destination)
    raw = read_regular(receipt,16*1024)
    if sha256(raw).hexdigest()!=receipt_sha256:
        raise ValueError("receipt SHA-256 differs")
    manifest = json.loads(raw.decode("utf8"),object_pairs_hook=unique_fields)
    if (not isinstance(manifest,dict) or manifest.get("schema")!="autobookforge.asset-derivative-receipt.v1"
            or not isinstance(manifest.get("assets"),list) or not 1<=len(manifest["assets"])<=4):
        raise ValueError("choose the original local derivative receipt")
    records = [r for r in manifest["assets"] if isinstance(r,dict) and r.get("output")==derivative]
    if len(records)!=1:
        raise ValueError("choose one distinct exact derivative from the receipt")
    row = records[0]
    if (row.keys()!=CROP_FIELDS or row["resize_method"]!="lanczos"
            or not leaf(row["source"]) or Path(row["source"]).suffix.lower() not in (".png",".jpg",".jpeg")
            or not all(isinstance(row[k],str) and DIGEST.fullmatch(row[k]) for k in ("source_sha256","derivative_sha256"))
            or not isinstance(row["resize"],list) or len(row["resize"])!=2
            or any(type(v) is not int or not 1<=v<=4096 for v in row["resize"])):
        raise ValueError("proof only supports an explicit existing static crop, not a fit receipt")
    source_path = folder.parent/row["source"]
    source = read_regular(source_path,MAX_FILE_BYTES)
    derived = read_regular(folder/derivative,MAX_RENDER_FILE)
    if sha256(source).hexdigest()!=row["source_sha256"] or sha256(derived).hexdigest()!=row["derivative_sha256"]:
        raise ValueError("source or derivative digest differs")
    replay, record = _render({"source":row["source"],"crop":row["crop"],"resize_width":row["resize"][0]},
                             source,MAX_SOURCE_PIXELS)
    if record["source_size"]!=row["source_size"] or record["resize"]!=row["resize"]:
        raise ValueError("dimensions do not match independently replayed crop")
    with (Image.open(BytesIO(replay),formats=("PNG",)) as expected,
          Image.open(BytesIO(derived),formats=("PNG",)) as stored):
        if (expected.mode!=stored.mode or expected.size!=stored.size or expected.tobytes()!=stored.tobytes()):
            raise ValueError("decoded derivative does not match independently replayed crop pixels")
        size = [3*width+72,height+95]
        with (Image.open(BytesIO(source),formats=("PNG","JPEG")) as original,
              original.convert("RGBA") as full, stored.convert("RGBA") as trimmed,
              Image.new("RGB",size,"#f4f0e7") as canvas):
            draw = ImageDraw.Draw(canvas)
            draw.text((18,12),"Author crop comparison / exact recorded operation",fill="#292c28",
                      font=ImageFont.load_default(size=20))
            draw.text((18,height+70),"Same display box / no upscale / no use, device or print approval",
                      fill="#292c28",font=ImageFont.load_default(size=12))
            fitted = [
                _slot(draw,canvas,"Chosen rectangle on source",full,(width,height),18,62,row["crop"]),
                _slot(draw,canvas,"Alternate: retain whole source",full,(width,height),36+width,62),
                _slot(draw,canvas,"Existing cropped derivative",trimmed,(width,height),54+2*width,62)]
            with BytesIO() as buf:
                canvas.save(buf,format="PNG",compress_level=6)
                png = buf.getvalue()
    report = {"schema":"autobookforge.author-crop-comparison.v1","receipt_sha256":receipt_sha256,
              "source_sha256":row["source_sha256"],"derivative_sha256":row["derivative_sha256"],
              "source_pixels":row["source_size"],"author_crop_xyxy_exclusive":row["crop"],
              "derivative_pixels":row["resize"],"replayed_pixels_equal":True,
              "replay_png_bytes_equal": replay==derived, "display_box_pixels":[width,height],
              "uncropped_fit_pixels":fitted[1],"cropped_fit_pixels":fitted[2],"canvas_pixels":size,
              "proof_sha256":sha256(png).hexdigest(),"rights_verified":False,"publication_approved":False}
    destination.mkdir()
    with (destination/"comparison.png").open("xb") as stream:
        stream.write(png)
    with (destination/"comparison.json").open("xb") as stream:
        stream.write((json.dumps(report,indent=2)+"\n").encode())
    return report


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for field in ("receipt","receipt_sha256","derivative","output"):
        parser.add_argument(field)
    parser.add_argument("--width",type=int,default=320)
    parser.add_argument("--height",type=int,default=220)
    try:
        print(json.dumps(prepare(**vars(parser.parse_args()))))
    except (OSError,ValueError,RecursionError) as exc:
        parser.error(str(exc))


if __name__=="__main__":
    main()
