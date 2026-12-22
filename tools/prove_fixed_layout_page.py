"""Static exact authored viewport proof for an explicitly selected native FXL EPUB page."""
import argparse
from hashlib import sha256
from html import escape,unescape
from io import BytesIO
import json
from pathlib import Path
import re
import stat
import secrets
import subprocess
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET
from zipfile import ZipFile,BadZipFile

from check_epub_stylesheet_links import HTML,OPF
from editorial_proposal import read_bounded,write_new
from prove_epub_chapter_browser import CHROME,frame_source
from validation_storage_budget import admit_proof

MAX_EPUB=32*1024*1024


def fixed_page(artifact,ordinal):
    if not isinstance(artifact,bytes) or len(artifact)>MAX_EPUB or type(ordinal) is not int or ordinal<1:
        raise ValueError("need exact bounded fixed-layout EPUB and positive spine ordinal")
    with ZipFile(BytesIO(artifact)) as archive:
        def read(name,limit):
            info=archive.getinfo(name)
            if info.file_size>limit or stat.S_ISLNK(info.external_attr >> 16):
                raise ValueError("native page geometry entry exceeds bound")
            return archive.read(info)
        opf=ET.fromstring(read("EPUB/content.opf",1024*1024))
        meta=opf.findall(f"{OPF}metadata/{OPF}meta")
        if [node.text for node in meta if node.get("property")=="rendition:layout"]!=["pre-paginated"]:
            raise ValueError("not an explicit native fixed-layout EPUB")
        ids={item.get("id"):item.get("href") for item in opf.findall(f"{OPF}manifest/{OPF}item")}
        spine=opf.findall(f"{OPF}spine/{OPF}itemref")
        if ordinal>len(spine):
            raise ValueError("fixed page ordinal out of range")
        href=ids.get(spine[ordinal-1].get("idref"),"")
        if not re.fullmatch(r"chap_[0-9]{4}\.xhtml",href):
            raise ValueError("choose exact native fixed page")
        doc=ET.fromstring(read("EPUB/"+href,1024*1024))
        views=[node.get("content") for node in doc.findall(f"{HTML}head/{HTML}meta") if node.get("name")=="viewport"]
        if len(views)!=1 or not isinstance(views[0],str):
            raise ValueError("native page needs one authored viewport")
        match=re.fullmatch(r"width=([0-9]{3,4}),height=([0-9]{3,4})",views[0])
        if not match:
            raise ValueError("invalid explicit fixed page geometry")
        width,height=map(int,match.groups())
        if not 240<=width<=2048 or not 240<=height<=2048:
            raise ValueError("fixed page outside native geometry limits")
        mains=doc.findall(f".//{HTML}main")
        if len(mains)!=1 or not (mains[0].get("class") or "").startswith("abf-fixed-page "):
            raise ValueError("not a native authored fixed-layout page")
    return {"epub_sha256":sha256(artifact).hexdigest(),"spine_ordinal":ordinal,"width":width,"height":height,
            "css_on":frame_source(artifact,ordinal,True),"css_off":frame_source(artifact,ordinal,False)}


MEASURE="""
addEventListener('load',()=>{
 const frame=document.querySelector('iframe'), doc=frame.contentDocument, page=doc.querySelector('main');
 const box=node=>{const r=node.getBoundingClientRect();return {x:r.x,y:r.y,width:r.width,height:r.height,
  scrollWidth:node.scrollWidth,clientWidth:node.clientWidth,scrollHeight:node.scrollHeight,clientHeight:node.clientHeight};};
 document.getElementById('result').textContent=JSON.stringify({
   width:frame.contentWindow.innerWidth,height:frame.contentWindow.innerHeight,page:box(page),
   document:box(doc.documentElement),
   zones:[...doc.querySelectorAll('main img,main figcaption,main section')].map(n=>({tag:n.tagName.toLowerCase(),...box(n)})),
   ruby_count:doc.querySelectorAll('ruby').length, ruby_readings:[...doc.querySelectorAll('rt')].map(n=>n.textContent)
 });
});
"""


def shell(frame,w,h):
    nonce=secrets.token_hex(16)
    return ("<!doctype html><meta charset=utf-8>"
            "<meta http-equiv=Content-Security-Policy content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'; "
            f"script-src 'nonce-{nonce}'; frame-src 'self' about:; connect-src 'none'; form-action 'none'; base-uri 'none'\">"
            "<style>body{margin:0}iframe{border:0;display:block}pre{display:none}</style>"
            f'<iframe width="{w}" height="{h}" sandbox="allow-same-origin" srcdoc="{escape(frame,quote=True)}"></iframe>'
            f'<pre id="result"></pre><script nonce="{nonce}">{MEASURE}</script>')


def prove(path,ordinal,output,root,chrome=CHROME):
    admit_proof(root,output)
    if output.exists() or not chrome.is_file():
        raise ValueError("need new proof directory and installed local Chromium")
    page=fixed_page(read_bounded(path,MAX_EPUB),ordinal)
    w,h=page["width"],page["height"]
    if w>1200 or h>1600:
        raise ValueError("actual browser proof restricted to 1200×1600 for resource safety")
    flags=["--headless","--disable-gpu","--no-first-run","--disable-extensions","--disable-component-update",
           "--disable-sync","--no-default-browser-check","--disable-background-networking","--disable-crash-reporter",
           "--proxy-server=http://127.0.0.1:9","--proxy-bypass-list=<-loopback>",
           "--host-resolver-rules=MAP * ~NOTFOUND","--virtual-time-budget=1500","--dump-dom"]
    report={k:v for k,v in page.items() if k not in ("css_on","css_off")}
    report.update(kind="fixed-layout-static-browser-proof-v1",cases=[],publication_approved=False,reader_verified=False)
    shots={}
    with TemporaryDirectory(prefix=".abf-fxl-proof-",dir=output.parent) as scratch:
        scratch=Path(scratch)
        for key in ("css_on","css_off"):
            src,shot=scratch/(key+".html"),scratch/(key+".png")
            src.write_text(shell(page[key],w,h),encoding="utf8")
            done=subprocess.run([str(chrome.resolve()),*flags,f"--user-data-dir={scratch/'profile'}",
                                 f"--window-size={max(500,w+20)},{h+40}",f"--screenshot={shot}",src.as_uri()],
                                capture_output=True,timeout=30,check=False)
            match=re.search(rb'<pre id="result">([^<]+)</pre>',done.stdout)
            if done.returncode or match is None or not shot.is_file():
                raise ValueError("static fixed-layout browser did not return proof")
            obs=json.loads(unescape(match.group(1).decode("utf8")))
            report["cases"].append({"case":key,"screenshot":shot.name,**obs})
            shots[shot.name]=read_bounded(shot,2*1024*1024)
    output.mkdir()
    for name,data in shots.items():
        write_new(output/name,data)
    write_new(output/"report.json",(json.dumps(report,ensure_ascii=False,indent=2)+"\n").encode("utf8"))
    return report


def prepare_only(path,ordinal,output,root):
    """Write two static offline review pages, without launching a browser or certifying geometry."""
    admit_proof(root,output)
    if output.exists():
        raise ValueError("need a new review directory")
    page=fixed_page(read_bounded(path,MAX_EPUB),ordinal)
    w,h=page["width"],page["height"]
    output.mkdir()
    for key in ("css_on","css_off"):
        write_new(output/(key+".html"),shell(page[key],w,h).encode("utf8"))
    report={k:v for k,v in page.items() if k not in ("css_on","css_off")}
    report.update(kind="fixed-layout-static-review-pages-v1",browser_executed=False,
                  publication_approved=False,reader_verified=False,
                  files=["css_on.html","css_off.html"])
    write_new(output/"report.json",(json.dumps(report,ensure_ascii=False,indent=2)+"\n").encode("utf8"))
    return report


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("path",type=Path)
    parser.add_argument("ordinal",type=int)
    parser.add_argument("output",type=Path)
    parser.add_argument("--root",required=True,type=Path)
    parser.add_argument("--chrome",type=Path,default=CHROME)
    parser.add_argument("--prepare-only",action="store_true")
    try:
        args=vars(parser.parse_args())
        prepare=args.pop("prepare_only")
        if prepare:
            args.pop("chrome")
        result=(prepare_only if prepare else prove)(**args)
        print(json.dumps(result,ensure_ascii=True,indent=2))
    except (OSError,ValueError,KeyError,ET.ParseError,BadZipFile,subprocess.TimeoutExpired) as error:
        parser.error(str(error))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
