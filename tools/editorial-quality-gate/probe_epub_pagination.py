"""Private Chromium page-break simulation; not an EPUB reading-system test."""
import argparse
import json
from pathlib import Path
import re
import secrets
import tempfile
import threading

import capture_epub_contact_sheet as h

PAGE_HEIGHT = 610
PAGING = r"""
const size=w.innerWidth;
const height=610;
if(w.innerHeight!==height)return;
const gap=24;
const stride=size+gap;
const scale=location.pathname.includes('/scene-stress/');
if(scale){
 const nodes=[...d.querySelectorAll('h1,h2,h3,p,a,aside,figcaption,small,strong,sup')];
 const sizes=nodes.map(e=>{const c=w.getComputedStyle(e);return [parseFloat(c.fontSize),parseFloat(c.lineHeight)];});
 nodes.forEach((e,i)=>{const [font,line]=sizes[i];if(Number.isFinite(font))e.style.fontSize=font*2+'px';if(Number.isFinite(line))e.style.lineHeight=line*2+'px';});
}
Object.assign(d.documentElement.style,{overflow:'hidden',margin:'0',padding:'0'});
Object.assign(d.body.style,{overflow:'hidden',margin:'0',padding:'0'});
const view=d.createElement('div');
Object.assign(view.style,{width:size+'px',height:height+'px',overflow:'hidden',direction:'ltr'});
const columns=d.createElement('div');
Object.assign(columns.style,{width:size+'px',height:height+'px',columnWidth:size+'px',columnCount:'1',
 columnGap:gap+'px',columnFill:'auto',overflow:'visible',margin:'0',padding:'0'});
const published=d.querySelector('.abf-chapter');
if(!published)return;
published.replaceWith(view);
view.append(columns);columns.append(published);
const origin=()=>view.getBoundingClientRect();
const toPage=r=>Math.max(0,Math.floor((r.left-origin().left+view.scrollLeft+.5)/stride));
const boxes=e=>[...e.getClientRects()].filter(r=>r.width>0&&r.height>0);
const textBoxes=e=>{
 const r=d.createRange();r.selectNodeContents(e);
 return [...r.getClientRects()].filter(x=>x.width>0&&x.height>0);
};
const allPages=rects=>[...new Set(rects.map(toPage))].sort((a,b)=>a-b);
const vertical=rects=>rects.reduce((m,r)=>Math.max(m,r.bottom-origin().top-height),0);
const figure=published.querySelector('.abf-scene-plate');
const art=figure?.querySelector('img');
const caption=figure?.querySelector('figcaption');
if(!figure||!art||!caption||!art.complete||!art.naturalWidth)return;
const artBoxes=boxes(art),captionText=textBoxes(caption);
if(!artBoxes.length||!captionText.length)return;
const artPages=allPages(artBoxes),captionPages=allPages(captionText);
const decoded=art.naturalWidth;
const lookup=a=>{
 const dest=new URL(a.href);
 if(dest.origin!==w.location.origin||dest.pathname!==w.location.pathname||!dest.hash)return null;
 return d.getElementById(decodeURIComponent(dest.hash.slice(1)));
};
const pageOf=e=>{
 const r=boxes(e)[0];return r?toPage(r):null;
};
const visit=page=>{
 if(page===null)return null;
 view.scrollLeft=page*stride;
 return Math.round(view.scrollLeft/stride);
};
const links=[...published.querySelectorAll('.abf-noteref[href]')].map(ref=>{
 const target=lookup(ref);
 const back=[...(target?.querySelectorAll('a[href]')??[])].find(n=>lookup(n)===ref);
 const source=pageOf(ref);
 const destination=target?pageOf(target):null;
 const went=visit(destination);
 const returned=back?visit(pageOf(lookup(back))):null;
 view.scrollLeft=0;
 return {sourcePage:source,destinationPage:destination,activeDestinationPage:went,activeReturnPage:returned,
  exactBacklink:!!back,simulatedRoundTrip:source!==null&&destination!==null&&destination===went&&source===returned};
});
const bodyPages=Math.max(1,Math.ceil((view.scrollWidth+gap-.5)/stride));
const occupiedPages=new Set();
const addOccupied=r=>{
 if(r.width<=0||r.height<=0||r.bottom<=origin().top||r.top>=origin().top+height)return;
 occupiedPages.add(toPage(r));
};
const walker=d.createTreeWalker(published,NodeFilter.SHOW_TEXT);
let text;
while(text=walker.nextNode()){
 if(text.textContent.trim())for(const r of textBoxes(text))addOccupied(r);
}
for(const image of published.querySelectorAll('img'))if(image.complete&&image.naturalWidth)for(const r of boxes(image))addOccupied(r);
const maxScrollPx=view.scrollWidth-view.clientWidth;
const lastReachable=Math.floor((maxScrollPx+1)/stride);
const emptyReachable=Array.from({length:lastReachable+1},(_,page)=>page).filter(page=>!occupiedPages.has(page));
const metrics={width:size,height,simulated:true,textScale:scale?2:1,pages:bodyPages,
 maxScrollPx,columnStride:stride,emptyReachable,
 scene:{sourceImageDecodedWidth:decoded,imageHeight:Math.round(artBoxes[0].height),imagePages:artPages,
 captionTextPages:captionPages,imageBottomBeyondPagePx:Math.max(0,Math.round(vertical(artBoxes))),
 sharesAnySimulatedPage:artPages.some(p=>captionPages.includes(p)),captionStartsAfterArtPage:captionPages[0]>artPages.at(-1)},
 noteLinks:links};
document.getElementById('metrics').textContent=JSON.stringify(metrics);
"""


def regression_issues(row):
    """Small mechanical gates; not a layout grade or whitespace preference."""
    issues = []
    if row.get("height") != PAGE_HEIGHT:
        issues.append("wrong-model-height")
    if row.get("emptyReachable") != []:
        issues.append("empty-reachable-pages")
    scene = row.get("scene", {})
    if not scene.get("sourceImageDecodedWidth") or scene.get("imageBottomBeyondPagePx") != 0:
        issues.append("art-not-decoded-or-over-page")
    art, caption = scene.get("imagePages", []), scene.get("captionTextPages", [])
    if not caption or caption[0] not in art:
        issues.append("caption-start-not-on-art-page")
    links = row.get("noteLinks", [])
    if not links or not all(link.get("exactBacklink") and link.get("simulatedRoundTrip") for link in links):
        issues.append("note-link-round-trip")
    return issues


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("baseline", "candidate"):
        parser.add_argument(name,type=Path)
        parser.add_argument(name+"_sha")
    parser.add_argument("--out",type=Path,required=True,help="New JSON proof file directly under project target/")
    parser.add_argument('--strict-candidate',action='store_true',help='Fail when the candidate violates the fixture page/art/note invariants; still save the exact report.')
    args=parser.parse_args()
    if not all(re.fullmatch(r"[0-9a-fA-F]{64}",s) for s in (args.baseline_sha,args.candidate_sha)):
        parser.error("both exact SHA256 values are required")
    parent=h.ordinary_local(args.out.parent,"directory")
    if parent!=h.ordinary_local(h.PROJECT/"target","directory") or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,63}\.json",args.out.name):
        parser.error("--out must be a new simple JSON directly under project target/")
    output=parent/args.out.name
    try:
        output.lstat()
    except FileNotFoundError:
        pass
    else:
        parser.error("output exists and will not be overwritten")
    chrome=h.ordinary_local(h.CHROME,"file")
    books={"baseline":h.Book(args.baseline,args.baseline_sha),"candidate":h.Book(args.candidate,args.candidate_sha)}
    nonce=secrets.token_hex(16)
    result={"scope":"Chromium CSS columns page-break simulation; neither native EPUB reader nor print or publication proof",
            "limitations":["Fixed viewport height; varied readers can paginate differently.",
                           "Note navigation checks exact chapter anchor/backlink and moves the simulated viewport, not an EPUB reader popup.",
                           "No physical device, assistive technology, publication or rights signoff."],
            "page_height_css_px":PAGE_HEIGHT,"books":{}}
    for book in books.values():
        if "illustration" not in book.pages:
            parser.error("both packages need an explicitly detected scene page")
        book.pages["scene"]=book.pages["scene-stress"]=book.pages["illustration"]
    h.FOCUS.update({"scene":"h1","scene-stress":"h1"})
    h.WRAPPER=h.WRAPPER.replace('height="{height}"',f'height="{PAGE_HEIGHT}"')
    start=h.SCRIPT.index("const focus=")
    end=h.SCRIPT.rindex("});")
    h.SCRIPT=h.SCRIPT[:start]+PAGING+h.SCRIPT[end:]
    with h.ThreadingHTTPServer(("127.0.0.1",0),h.handler_for(books,nonce)) as server:
        threading.Thread(target=server.serve_forever,daemon=True).start()
        try:
            with tempfile.TemporaryDirectory(prefix="abf-private-page-model-",dir=parent) as tmp:
                for key,book in books.items():
                    rows=[]
                    for width in (320,778):
                        for role in ("scene","scene-stress"):
                            url=f"http://127.0.0.1:{server.server_port}/view/{nonce}/{key}/{role}/{width}/on"
                            metrics,_=h.capture(chrome,url,Path(tmp),width)
                            if not metrics.get("noteLinks"):
                                raise ValueError("scene omits any measured note/backlink")
                            metrics['regressionIssues']=regression_issues(metrics)
                            rows.append(metrics)
                    result["books"][key]={"sha256":book.sha,"tested":rows}
        finally:
            server.shutdown()
            for book in books.values():
                book.archive.close()
    h.ordinary_local(parent,"directory")
    with output.open("x",encoding="utf-8") as handle:
        json.dump(result,handle,indent=2,sort_keys=True)
    print("Private simulated page-break and note evidence written; not a real EPUB-reader check.")
    if args.strict_candidate and any(row["regressionIssues"] for row in result["books"]["candidate"]["tested"]):
        raise SystemExit(1)


if __name__=="__main__":
    main()
