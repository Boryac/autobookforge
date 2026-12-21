"""Local, single-specimen proof of exact self-contained cover SVG typography."""
import argparse, base64, hashlib, json, pathlib, subprocess, time, urllib.request, xml.etree.ElementTree as ET
import pymupdf
from tempfile import TemporaryDirectory
from websockets.sync.client import connect
def pinned(file, size, digest):
 file=pathlib.Path(file).absolute()
 if any(p.is_symlink() or p.is_junction() for p in (file,*file.parents)):
  raise ValueError("Linked paths are not supported.")
 if not file.is_file() or not 0 < file.stat().st_size <= size:
  raise ValueError("The named file is absent or exceeds its permitted size.")
 with file.open("rb") as handle:
  data=handle.read(size+1)
 if hashlib.sha256(data).hexdigest()!=digest:
  raise ValueError("The named file does not match the approved artifact.")
 return data

ap=argparse.ArgumentParser(description="Exact P70 digital-review specimen typography, not a generic SVG processor.")
for field in ("svg","font","license","chrome","out"):
 ap.add_argument("--"+field,required=True)
args=ap.parse_args()
folder=pathlib.Path(args.out).absolute()
if not folder.parent.is_dir() or any(p.is_symlink() or p.is_junction() for p in (folder,*folder.parents)):
 raise ValueError("Expected a fresh folder under an ordinary parent.")
inp=pinned(args.svg,1_100_000,"406ac4a55ee2f5473151d91a3da3ff7f2b2e2cefb17240ce2ec72f3027d25ef6").decode("utf8")
font=pinned(args.font,1_204_208,"14d360ee1b76655da9276628b229e11671bc1f5d1083636144db6677d452cf55")
license_bytes=pinned(args.license,4492,"75784a295293a8992f5a8d99210566e0064a012e6dab6731305e3787f15896c7")
f=pymupdf.Font(fontbuffer=font)
rect=ET.fromstring(inp)
strings=[n.text for n in rect.findall('.//{http://www.w3.org/2000/svg}text')]
assert all(f.has_glyph(ord(c),fallback=False) for s in strings for c in s)
assert not f.has_glyph(ord('潮'),fallback=False)
styles='@font-face{font-family:ABFProofSerif;src:url(data:font/ttf;base64,'+base64.b64encode(font).decode()+') format("truetype");font-weight:200 900;}'
svg=inp.replace('<title>','<style>'+styles+'</style><title>',1).replace('font-family="sans-serif"','font-family="ABFProofSerif"')
chrome=pathlib.Path(args.chrome).resolve(strict=True)
if chrome.name.casefold() != "chrome.exe":
 raise ValueError("Expected installed Chromium chrome.exe.")
folder.mkdir(exist_ok=False)
path=folder/'source-serif-cover.svg'
path.write_text(svg,encoding='utf8')
(folder/'LICENSE.md').write_bytes(license_bytes)
private=TemporaryDirectory(prefix="chrome-",dir=folder)
profile=pathlib.Path(private.name)
p=subprocess.Popen([chrome,'--headless=new','--no-first-run','--disable-background-networking','--remote-debugging-port=0','--user-data-dir='+str(profile),'about:blank'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
try:
 for _ in range(100):
  try:
   port=(profile/'DevToolsActivePort').read_text().splitlines()[0]
   tabs=json.load(urllib.request.urlopen('http://127.0.0.1:'+port+'/json/list'))
   if tabs: break
  except OSError: pass
  time.sleep(.1)
 else: raise RuntimeError('Chromium CDP unreachable')
 with connect(tabs[0]['webSocketDebuggerUrl'],max_size=15_000_000) as ws:
  counter=0
  def call(method,params={}):
   global counter
   counter+=1
   ws.send(json.dumps(dict(id=counter,method=method,params=params)))
   while True:
    r=json.loads(ws.recv(timeout=12))
    if r.get('id')==counter:
     assert 'error' not in r,r
     return r['result']
  call('Page.enable')
  call('DOM.enable')
  call('CSS.enable')
  call('Network.enable')
  call('Network.setBlockedURLs',{'urls':['http://*','https://*']})
  call('Page.navigate',{'url':path.as_uri()})
  for _ in range(100):
   result=call('Runtime.evaluate',{'expression':'!!document.querySelector("svg text")','returnByValue':True})['result']
   if result.get('value'): break
   time.sleep(.1)
  metrics=call('Runtime.evaluate',dict(expression="""(async()=>{await document.fonts.load('16px ABFProofSerif'); await document.fonts.ready; return Array.from(document.querySelectorAll('text')).map(n=>{const r=n.getBBox();return {text:n.textContent, x:r.x,y:r.y,w:r.width,h:r.height, clip:n.parentNode.getAttribute('clip-path'), credit:n.parentNode.id==='front-review-credit', family:getComputedStyle(n).fontFamily}})})()""",awaitPromise=True,returnByValue=True))['result']['value']
  top=call('DOM.getDocument')['root']['nodeId']
  nodes=call('DOM.querySelectorAll',{'nodeId':top,'selector':'text'})['nodeIds']
  fonts=[call('CSS.getPlatformFontsForNode',{'nodeId':n})['fonts'] for n in nodes]
  assert len(metrics)==len(strings)==len(fonts)
  assert all(len(x)==1 and x[0]['isCustomFont'] and 'Source Serif' in x[0]['familyName'] for x in fonts),fonts
  defs={n.get('id'):next(iter(n)) for n in rect.findall('.//{http://www.w3.org/2000/svg}clipPath')}
  for m in metrics:
   if m['clip'] or m['credit']:
    box=defs[m['clip'][5:-1]] if m['clip'] else rect.find(".//{http://www.w3.org/2000/svg}g[@id='front-review-credit']/{http://www.w3.org/2000/svg}rect")
    x,y,w,h=[float(box.get(k)) for k in ('x','y','width','height')]
    assert x<=m['x'] and m['x']+m['w']<=x+w and y<=m['y'] and m['y']+m['h']<=y+h,(m,box.attrib)
  png=call('Page.captureScreenshot',{'format':'png'})['data']
  (folder/'visual.png').write_bytes(base64.b64decode(png,validate=True))
  (folder/'result.json').write_text(json.dumps(dict(metrics=metrics,fonts=fonts,svg_digest=hashlib.sha256(path.read_bytes()).hexdigest()),indent=2),encoding='utf8')
finally:
 p.terminate()
 p.wait(timeout=10)
 private.cleanup()

