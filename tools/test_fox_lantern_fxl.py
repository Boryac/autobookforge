from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.fixed_layout_edition import build_fixed_layout_edition
from make_chapter_texture import render_texture
from prepare_asset_derivatives import _fit_size
from PIL import Image, ImageDraw, ImageFont

AUTHOR = Path(__file__).resolve().parents[1]/"docs"/"FOX-LANTERN-FXL-PAGES.json"
X = "{http://www.w3.org/1999/xhtml}"
O = "{http://www.idpf.org/2007/opf}"


def build(root):
    raw=AUTHOR.read_bytes()
    authored=root/"pages.json"
    authored.write_bytes(raw)
    spec=json.loads(raw)
    for page in spec["pages"]:
        picture=render_texture(Path(page["png"]).stem)
        if sha256(picture).hexdigest()!=page["sha256"]:
            raise ValueError("generated illustration differs from the author fixture pin")
        (root/page["png"]).write_bytes(picture)
    path=build_fixed_layout_edition(authored,root/"fox-lantern-fixed.epub")
    return path,spec,sha256(raw).hexdigest()


def check(path,spec,manifest_pin):
    rows=[]
    with ZipFile(path) as book:
        opf=ET.fromstring(book.read("EPUB/content.opf"))
        rendition={m.attrib.get("property"):m.text for m in opf.findall(f"{O}metadata/{O}meta")}
        assert rendition["rendition:layout"]=="pre-paginated"
        assert rendition["rendition:spread"]=="none"
        assert [r.attrib["idref"] for r in opf.findall(f"{O}spine/{O}itemref")]==["fixed-page-001","fixed-page-002"]
        nav=ET.fromstring(book.read("EPUB/nav.xhtml"))
        ncx=ET.fromstring(book.read("EPUB/toc.ncx"))
        ns="{http://www.daisy.org/z3986/2005/ncx/}"
        assert [node.text for node in ncx.findall(f"{ns}navMap/{ns}navPoint/{ns}navLabel/{ns}text")]==[
            page["label"] for page in spec["pages"]]
        assert [a.text for a in nav.findall(f".//{X}nav//{X}a")[:2]]==[p["label"] for p in spec["pages"]]
        css=book.read("EPUB/fixed-layout.css").decode("utf8")
        def position(selector,box):
            value=f'left:{box["x"]}px;top:{box["y"]}px;width:{box["width"]}px;height:{box["height"]}px;'
            assert selector+" {"+value+"}" in css
        for i,page in enumerate(spec["pages"],1):
            key=f"{i:03d}"
            docpath=f"EPUB/chap_{i-1:04d}.xhtml"
            imagepath=f"EPUB/images/fixed-page-{key}.png"
            assert sha256(book.read(imagepath)).hexdigest()==page["sha256"]
            assert book.read(imagepath)==(path.parent/page["png"]).read_bytes()
            doc=ET.fromstring(book.read(docpath))
            view=[m.get("content") for m in doc.findall(f"{X}head/{X}meta") if m.get("name")=="viewport"]
            assert view==[f'width={page["width"]},height={page["height"]}']
            main=doc.find(f"{X}body/{X}main")
            assert main.attrib["aria-label"]==page["label"]
            assert [el.tag for el in main]==[X+"figure",X+"section",X+"section"]
            fig,child,parent=main
            assert [el.tag for el in fig]==[X+"img",X+"figcaption"]
            assert fig[0].attrib=={"src":imagepath.removeprefix("EPUB/"),"width":"216","alt":page["alt"]}
            assert fig[1].text==page["caption"]
            expected_child=page["reading_zones"]["child"]["text"]
            p=child.find(X+"p")
            ruby=p.find(X+"ruby")
            ruby_rule=page["reading_zones"]["child"]["ruby"][0]
            assert ruby.text==ruby_rule["base"] and ruby.find(X+"rt").text==ruby_rule["reading"]
            assert (p.text or "")+(ruby.text or "")+(ruby.tail or "")==expected_child
            assert parent.find(X+"p").text==page["reading_zones"]["parent"]["text"]
            assert child.attrib["aria-labelledby"]==child.find(X+"h2").attrib["id"]
            assert parent.attrib["aria-labelledby"]==parent.find(X+"h2").attrib["id"]
            cls=".abf-fixed-page-"+key
            assert cls+f' {{width:{page["width"]}px;height:{page["height"]}px;}}' in css
            position(cls+" img",page["image_box"])
            position(cls+" figcaption",page["caption_box"])
            for role in ("child","parent"):
                position(cls+" .abf-fixed-zone-"+role,page["reading_zones"][role]["box"])
            rows.append({"spine_ordinal":i,"page":page["label"],"art_sha256":page["sha256"],
                         "viewport_pixels":[page["width"],page["height"]],
                         "document_order":["image","caption","child","parent"],"authored_ruby":True})
    return {"manifest_sha256":manifest_pin,"epub_sha256":sha256(path.read_bytes()).hexdigest(),"pages":rows,
            "reader_verified":False,"audience_certified":False,"publication_approved":False}


def position_sheet(path,spec,manifest_pin,output):
    """Static source-vs-page geometry proof; boxes, not a reader engine."""
    report=check(path,spec,manifest_pin)
    colors={"image_box":"#526f82","caption_box":"#a16c43","child":"#467851","parent":"#777092"}
    f=ImageFont.load_default(size=14)
    with Image.new("RGB",(740,510),"#f2eee6") as illustration, ZipFile(path) as book:
        d=ImageDraw.Draw(illustration)
        d.text((17,12),"Fixed layout / source vs declared positions",fill="#252822",
               font=ImageFont.load_default(size=22))
        d.text((17,43),"Exact EPUB images  /  geometry overlay, not a reader rendering",fill="#3e4b45",font=f)
        d.line((17,67,722,67),fill="#958b7c")
        for i,page in enumerate(spec["pages"],1):
            y=82+(i-1)*185
            d.rounded_rectangle((17,y,723,y+170),radius=8,fill="#faf8f2")
            d.text((32,y+9),f"{i:02d}  Source image (whole)",fill="#231e1b",font=f)
            d.text((335,y+9),f"{i:02d}  Declared page",fill="#231e1b",font=f)
            source=f"EPUB/images/fixed-page-{i:03d}.png"
            with Image.open(BytesIO(book.read(source)),formats=("PNG",)) as original:
                iw,ih=_fit_size(*original.size,225,130)
                with original.resize((iw,ih),Image.Resampling.LANCZOS) as image:
                    illustration.paste(image,(32,y+33))
                scale=.205
                px,py=335,y+29
                pwidth,pheight=round(page["width"]*scale),round(page["height"]*scale)
                d.rectangle((px,py,px+pwidth,py+pheight),fill="#fff",outline="#5f5d54")
                boxes=[("image_box",page["image_box"]),("caption_box",page["caption_box"]),
                       ("child",page["reading_zones"]["child"]["box"]),
                       ("parent",page["reading_zones"]["parent"]["box"])]
                for key,box in boxes:
                    x0,y0=px+round(box["x"]*scale),py+round(box["y"]*scale)
                    w,h=round(box["width"]*scale),round(box["height"]*scale)
                    if key=="image_box":
                        dw,dh=_fit_size(*original.size,w,h)
                        with original.resize((dw,dh),Image.Resampling.LANCZOS) as image:
                            illustration.paste(image,(x0+(w-dw)//2,y0+(h-dh)//2))
                    d.rectangle((x0,y0,x0+w,y0+h),outline=colors[key],width=1)
            for k,(key,box) in enumerate(boxes):
                ypos=y+36+k*29
                d.rectangle((509,ypos,519,ypos+10),fill=colors[key])
                title={"image_box":"Image","caption_box":"Live caption","child":"Child live text","parent":"Parent live text"}[key]
                d.text((525,ypos-3),f'{title}: {box["width"]} x {box["height"]}',fill="#292822",font=f)
                d.text((525,ypos+11),f'x {box["x"]} / y {box["y"]}',fill="#5b564d",font=ImageFont.load_default(size=11))
        d.text((17,463),"Source and page shown at review scale; labels describe roles, not live-text rendering.",
               fill="#3e4b45",font=f)
        with output.open("xb") as stream:
            illustration.save(stream,format="PNG",compress_level=6)
    report["geometry_proof_sha256"]=sha256(output.read_bytes()).hexdigest()
    report["geometry_proof_pixels"]=[740,510]
    return report



class FoxLanternFXLTest(unittest.TestCase):
    def test_authored_two_page_native_fixed_edition_and_exact_static_evidence(self):
        with TemporaryDirectory() as tmp:
            root=Path(tmp)
            artifact,spec,pin=build(root)
            output=root/"positions.png"
            report=position_sheet(artifact,spec,pin,output)
            self.assertEqual(report["geometry_proof_sha256"],sha256(output.read_bytes()).hexdigest())
            with Image.open(output) as generated:
                self.assertEqual(generated.size,(740,510))
            self.assertEqual(len(report["pages"]),2)
            self.assertFalse(report["reader_verified"])
            self.assertFalse(report["publication_approved"])
            with self.assertRaises(FileExistsError):
                build_fixed_layout_edition(root/"pages.json",artifact)
            picture=root/spec["pages"][1]["png"]
            picture.write_bytes(picture.read_bytes()+b"stale")
            with self.assertRaises(ValueError):
                build_fixed_layout_edition(root/"pages.json",root/"bad.epub")
            self.assertFalse((root/"bad.epub").exists())
