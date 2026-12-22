"""Create private local contact sheets for two checksum-pinned exported EPUBs.

Requires installed Chrome and Pillow. No remote resources, book scripts, publication,
print/device simulation, rights inference or automatic quality grade.
"""
import argparse
import concurrent.futures
import hashlib
import html
import io
import re
import json
import mimetypes
import ctypes
import os
import stat
from pathlib import Path
import secrets
import subprocess
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import quote, unquote, urlsplit
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from check_book_roles import CAPS, CONTAINER, EPUB, OPF, XHTML, member_name, resolve

PROJECT = Path(os.path.abspath(__file__)).parents[2]
CHROME = Path(r"C:\Program Files\Google\Chrome\Application\chrome.exe")
ASSETS = {".xhtml", ".html", ".css", ".svg", ".png", ".jpeg", ".jpg", ".gif", ".webp", ".otf", ".ttf", ".woff", ".woff2"}
MAX_PANELS = 28
REQUIRED = {"cover", "half-title", "title", "navigation", "first", "subsequent", "credits", "colophon"}
FOCUS = {"cover": "img", "title": "h1", "half-title": "h1", "navigation": "nav", "first": "h1",
         "subsequent": "h1", "illustration": "figure:not(.abf-chapter-opener-art)",
         "hero": ".abf-chapter-opener-art", "chapter-notes": "aside", "notes": "aside",
         "credits": "h1", "colophon": "h1"}
SCROLL = {"illustration", "hero", "chapter-notes"}
CHILD = "default-src 'none'; img-src 'self' data:; font-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'none'; connect-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'"
WRAPPER = """<!doctype html><meta charset=utf-8><style>
html,body{{margin:0;padding:0}}iframe{{border:0;display:block}}
</style><iframe title="Exact EPUB source viewport" width="{width}" height="{height}" sandbox="allow-same-origin" data-focus="{focus}" data-scroll="{scroll}" src="{src}"></iframe>
<pre id="metrics" hidden></pre><script nonce="{nonce}">{script}</script>"""
SCRIPT = """document.querySelector('iframe').addEventListener('load',event=>{
const w=event.target.contentWindow,d=w.document;
if(!d.body)return;
const focus=event.target.dataset.focus;
const item=focus?d.querySelector(focus):null;
if(item && event.target.dataset.scroll==='yes')w.scrollTo(0,Math.max(0,item.getBoundingClientRect().top-12));
const focusBox=item?item.getBoundingClientRect():null;
const focusVisible=!!focusBox && focusBox.width>0 && focusBox.height>0 && focusBox.bottom>0 && focusBox.top<w.innerHeight;
const allImages=[...d.images];
const decoded=allImages.filter(i=>i.complete && i.naturalWidth>0 && i.getBoundingClientRect().width>0 && i.getBoundingClientRect().height>0);
const focusImages=item?(item.matches('img')?[item]:[...item.querySelectorAll('img')]):[];
const focusImagesDecoded=focusImages.filter(i=>decoded.includes(i)).length;
const elements=[...d.querySelectorAll('h1,p,figure,figcaption,aside,img')].slice(0,12).map(e=>{
 const r=e.getBoundingClientRect(), c=w.getComputedStyle(e);
 return {tag:e.tagName,x:Math.round(r.x),y:Math.round(r.y),width:Math.round(r.width),height:Math.round(r.height),
 font:c.fontSize,line:c.lineHeight,loaded:e.localName==='img'?e.naturalWidth:null};
});
document.getElementById('metrics').textContent=JSON.stringify({width:w.innerWidth,height:w.innerHeight,
 clientWidth:d.documentElement.clientWidth,
 overflowPx:Math.max(0,d.documentElement.scrollWidth-d.documentElement.clientWidth),focusVisible,imageCount:allImages.length,
 decodedImages:decoded.length,focusImageCount:focusImages.length,focusImagesDecoded,elements});
});"""

def ordinary_local(path, kind):
    if os.name != "nt":
        raise ValueError("the contact sheet currently requires the trusted installed Windows Chrome")
    if ".." in path.parts:
        raise ValueError("parent traversals are not supported")
    p = Path(os.path.abspath(path))
    if not re.fullmatch(r"[A-Za-z]:", p.drive) or ctypes.windll.kernel32.GetDriveTypeW(p.anchor) not in (2, 3):
        raise ValueError("expected a local fixed/removable drive, not a UNC, device, or network drive")
    for component in [*reversed(p.parents), p]:
        info = component.lstat()
        if (stat.S_ISLNK(info.st_mode) or
                getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT):
            raise ValueError("symbolic links and reparse paths are refused")
        if component != p and not stat.S_ISDIR(info.st_mode):
            raise ValueError("expected ordinary directory ancestors")
    predicate = stat.S_ISDIR if kind == "directory" else stat.S_ISREG
    if not predicate(info.st_mode):
        raise ValueError("path is not an ordinary " + kind)
    return p


class Book:
    def __init__(self, path, expected):
        max_entries, max_sum, max_file, _ = CAPS
        self.path = ordinary_local(path, "file")
        if self.path.stat().st_size > max_sum:
            raise ValueError("EPUB exceeds input cap")
        with self.path.open("rb") as local:
            snapshot = local.read(max_sum + 1)
        if len(snapshot) > max_sum:
            raise ValueError("EPUB exceeds input cap")
        self.sha = hashlib.sha256(snapshot).hexdigest()
        if self.sha != expected.lower():
            raise ValueError("input SHA-256 did not match")
        self.archive = ZipFile(io.BytesIO(snapshot))
        self.lock = threading.Lock()
        entries = self.archive.infolist()
        self.files = {e.filename for e in entries if not e.is_dir()}
        if (len(entries) > max_entries or sum(x.file_size for x in entries) > max_sum or
                len(self.files) != sum(not e.is_dir() for e in entries) or
                any(not member_name(e.filename) or e.flag_bits & 1 or e.file_size > max_file for e in entries if not e.is_dir())):
            raise ValueError("unexpected archive member or archive caps exceeded")
        rootfiles = self.xml("META-INF/container.xml").findall(f"{CONTAINER}rootfiles/{CONTAINER}rootfile")
        if len(rootfiles) != 1:
            raise ValueError("expected one OPF root")
        package = rootfiles[0].get("full-path", "")
        opf = self.xml(package)
        manifest = {}
        self.nav = None
        for item in opf.findall(f"{OPF}manifest/{OPF}item"):
            if item.get("media-type") != "application/xhtml+xml":
                continue
            target = resolve(package, item.get("href", ""))
            if not target or target[1] or target[0] not in self.files:
                raise ValueError("invalid local XHTML manifest item")
            manifest[item.get("id")] = target[0]
            if "nav" in item.get("properties", "").split():
                self.nav = target[0]
        self.pages = {}
        chapters = []
        for leaf in opf.findall(f"{OPF}spine/{OPF}itemref"):
            if leaf.get("linear") == "no":
                continue
            path = manifest.get(leaf.get("idref"))
            if not path:
                raise ValueError("invalid XHTML spine")
            doc = self.xml(path)
            roles = {mark for n in doc.iter() if n.tag.startswith(XHTML) for mark in n.get(EPUB, "").split()}
            for label, role in (("cover", "cover"), ("half-title", "halftitlepage"), ("title", "titlepage"),
                                ("notes", "endnotes"), ("credits", "credits"), ("colophon", "colophon")):
                if role in roles:
                    self.pages.setdefault(label, path)
            if "chapter" in roles:
                chapters.append(path)
                figures = list(doc.iter(XHTML + "figure"))
                if any("abf-chapter-opener-art" in n.get("class", "").split() for n in figures):
                    self.pages.setdefault("hero", path)
                if any("abf-chapter-opener-art" not in n.get("class", "").split() for n in figures):
                    self.pages.setdefault("illustration", path)
                if "footnote" in roles:
                    self.pages.setdefault("chapter-notes", path)
        if not chapters:
            raise ValueError("no explicit chapter role in linear spine")
        self.pages["first"] = chapters[0]
        if len(chapters) > 1:
            self.pages["subsequent"] = chapters[1]
        if self.nav:
            self.pages["navigation"] = self.nav
        missing = REQUIRED.difference(self.pages)
        if missing:
            raise ValueError("missing mandatory review roles: " + ", ".join(sorted(missing)))

    def read(self, name):
        if name not in self.files:
            raise ValueError("missing member")
        with self.lock:
            return self.archive.read(name)

    def xml(self, name):
        with self.lock:
            if name not in self.files or self.archive.getinfo(name).file_size > CAPS[3]:
                raise ValueError("XML missing or exceeds cap")
        raw = self.read(name).decode("utf-8-sig")
        raw = raw.replace("<!DOCTYPE html>", "", 1)
        if "<!doctype" in raw.lower() or "<!entity" in raw.lower() or "\x00" in raw:
            raise ValueError("unsupported XML declaration")
        return ET.fromstring(raw)


def cases(book):
    plan = [("cover", 120, False), ("cover", 320, False), ("half-title", 778, False),
            ("title", 778, False), ("navigation", 320, False),
            ("first", 320, False), ("first", 778, False), ("subsequent", 320, False), ("subsequent", 778, False),
            ("hero", 320, False), ("hero", 778, False), ("illustration", 320, False), ("illustration", 778, False), ("notes", 320, False), ("notes", 778, False),
            ("chapter-notes", 320, False), ("chapter-notes", 778, False), ("credits", 778, False), ("colophon", 778, False),
            ("cover", 120, True), ("cover", 320, True), ("cover", 778, True), ("first", 320, True), ("first", 778, True),
            ("hero", 320, True), ("hero", 778, True), ("illustration", 320, True), ("illustration", 778, True)]
    return [row for row in plan[:MAX_PANELS] if row[0] in book.pages]


def handler_for(books, nonce):
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_args):
            pass
        def do_GET(self):
            url = urlsplit(self.path)
            try:
                route, token, which, rest = unquote(url.path).lstrip("/").split("/", 3)
                if token != nonce or which not in books:
                    raise ValueError()
                book = books[which]
                if route == "view":
                    role, width, mode = rest.split("/")
                    if width not in {"120", "320", "778"} or mode not in {"on", "off"}:
                        raise ValueError()
                    resource = quote(book.pages[role], safe="/")
                    src = "/asset/" + nonce + "/" + which + "/" + resource + ("?plain" if mode == "off" else "")
                    data = WRAPPER.format(width=width, height=850, src=html.escape(src), nonce=nonce, script=SCRIPT,
                                          focus=FOCUS[role], scroll="yes" if role in SCROLL else "no").encode()
                    mime = "text/html; charset=utf-8"
                    csp = f"default-src 'none'; frame-src 'self'; style-src 'unsafe-inline'; script-src 'nonce-{nonce}'"
                elif route == "asset":
                    ext = Path(rest).suffix.lower()
                    if ext not in ASSETS:
                        raise ValueError()
                    data = book.read(rest)
                    mime = mimetypes.guess_type("book" + ext)[0] or "application/octet-stream"
                    csp = CHILD
                    if ext in {".xhtml", ".html"}:
                        # Validate XML even for linked pages; grant scripts no permission.
                        root = book.xml(rest)
                        mime = "application/xhtml+xml; charset=utf-8"
                        if url.query == "plain":
                            for parent in root.iter():
                                for item in list(parent):
                                    if item.tag in {XHTML + "link", XHTML + "style"}:
                                        parent.remove(item)
                                parent.attrib.pop("style", None)
                            ET.register_namespace("", XHTML[1:-1])
                            data = ET.tostring(root, encoding="utf-8", xml_declaration=True)
                else:
                    raise ValueError()
            except (KeyError, ValueError, UnicodeError, ET.ParseError, OSError):
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Type", mime)
            self.send_header("Content-Security-Policy", csp)
            self.send_header("Cache-Control", "no-store")
            self.send_header("Referrer-Policy", "no-referrer")
            self.send_header("X-Content-Type-Options", "nosniff")
            self.end_headers()
            self.wfile.write(data)
    return Handler


def capture(chrome, url, work, width):
    key = secrets.token_hex(8)
    def run(extra):
        profile = work / (key + "-" + extra[0].split("=")[0][2:])
        cmd = [str(chrome), "--headless=new", "--disable-background-networking", "--disable-sync",
               "--disable-component-update", "--no-default-browser-check", "--disable-extensions",
               f"--proxy-server=http://127.0.0.1:{urlsplit(url).port}", "--proxy-bypass-list=127.0.0.1",
               "--no-first-run", "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
               "--virtual-time-budget=4000", "--disable-gpu", f"--window-size={max(width, 500)},850",
               f"--user-data-dir={profile}", *extra, url]
        return subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=40, check=True)
    out = run(["--dump-dom"]).stdout.decode("utf-8", "replace")
    match = re.search(r'<pre\b[^>]*\bid="metrics"[^>]*>(.*?)</pre>', out, re.S)
    if not match or not match.group(1).strip():
        raise ValueError(f"browser did not expose measurements (wrapper={bool(match)}, parsed={len(out)} characters)")
    metrics = json.loads(html.unescape(match.group(1)))
    if metrics["width"] != width:
        raise ValueError("browser measured the wrong viewport")
    shot = work / (key + ".png")
    run([f"--screenshot={shot}"])
    if not shot.is_file():
        raise ValueError("browser did not make the local image")
    return metrics, shot


def sheet(rows, sha, path):
    from PIL import Image, ImageDraw
    across, tilew, tileh = 4, 330, 410
    out = Image.new("RGB", (across * tilew, 38 + ((len(rows) + across - 1) // across) * tileh), "#e6e6e6")
    draw = ImageDraw.Draw(out)
    draw.text((12, 12), "Private browser QA | exact SHA-256 " + sha, fill="#000000")
    for i, (case, metrics, shot) in enumerate(rows):
        role, width, plain = case
        x, y = 10 + (i % across) * tilew, 38 + (i // across) * tileh
        draw.text((x, y), f"{role} | {width}px | CSS {'off' if plain else 'on'} | overflow {metrics['overflowPx']}px", fill="#000000")
        with Image.open(shot) as original:
            tile = original.convert("RGB").crop((0, 0, width, 850))
            tile.thumbnail((tilew - 20, tileh - 30))
            out.paste(tile, (x, y + 20))
    out.save(path)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("baseline", type=Path)
    p.add_argument("baseline_sha")
    p.add_argument("candidate", type=Path)
    p.add_argument("candidate_sha")
    p.add_argument("--out", required=True, type=Path, help="New immediate child directory of repo target/")
    args = p.parse_args()
    if not all(re.fullmatch("[0-9a-fA-F]{64}", v) for v in (args.baseline_sha, args.candidate_sha)):
        p.error("both exact SHA-256 inputs are required")
    try:
        target = ordinary_local(PROJECT / "target", "directory")
        parent = ordinary_local(args.out.parent, "directory")
        chrome = ordinary_local(CHROME, "file")
    except (OSError, ValueError) as error:
        p.error(str(error))
    if parent != target or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,63}", args.out.name):
        p.error("--out must be a new simple directory directly under repository target/")
    out = parent / args.out.name
    try:
        out.lstat()
    except FileNotFoundError:
        pass
    else:
        p.error("output already exists (including a dangling link)")
    from PIL import Image  # Fail before creating scratch if Pillow is missing.
    books = {"baseline": Book(args.baseline, args.baseline_sha), "candidate": Book(args.candidate, args.candidate_sha)}
    nonce = secrets.token_hex(16)
    with ThreadingHTTPServer(("127.0.0.1", 0), handler_for(books, nonce)) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            with tempfile.TemporaryDirectory(prefix="abf-private-contact-", dir=out.parent) as temp:
                work = Path(temp)
                report = {
                    "scope": "Chromium side-by-side visual reference only; not a qualifying improvement",
                    "comparison": "reference-only; independent trusted source/settings equivalence not established",
                    "holds": ["source-equivalence", "editorial-review", "rights-evidence", "physical-reader-or-print"],
                    "css_off_scope": "external/inline author styles removed for listed cover, first chapter, hero and figure tests; not a complete EPUB fallback or user-agent reset",
                    "styled_capture_height": 850, "books": {},
                }
                images = {}
                for key, book in books.items():
                    plan = cases(book)
                    def run(case):
                        role, width, plain = case
                        url = f"http://127.0.0.1:{server.server_port}/view/{nonce}/{key}/{role}/{width}/{'off' if plain else 'on'}"
                        metrics, shot = capture(chrome, url, work, width)
                        if not metrics.get("focusVisible"):
                            raise ValueError(f"{key}/{role}/{width}: required focus missing or invisible")
                        if metrics.get("decodedImages") != metrics.get("imageCount"):
                            raise ValueError(f"{key}/{role}/{width}: an expected XHTML image failed to decode or paint")
                        if role in {"cover", "hero", "illustration"} and not metrics.get("focusImagesDecoded"):
                            raise ValueError(f"{key}/{role}/{width}: required cover/hero/plate failed to decode or paint")
                        return case, metrics, shot
                    with concurrent.futures.ThreadPoolExecutor(3) as pool:
                        rows = list(pool.map(run, plan))
                    report["books"][key] = {"sha256": book.sha, "tested": [
                        {"role": role, "viewport": width, "css": not plain, **m}
                        for (role, width, plain), m, _ in rows]}
                    images[key] = work / (key + ".png")
                    sheet(rows, book.sha, images[key])
                ordinary_local(out.parent, "directory")
                out.mkdir()  # Create only; no assets or unreviewed raw screenshots retained.
                for key, img in images.items():
                    with (out / (key + ".png")).open("xb") as file:
                        file.write(img.read_bytes())
                with (out / "evidence.json").open("x", encoding="utf-8") as file:
                    json.dump(report, file, indent=2, sort_keys=True)
            print("Local contact sheets and machine geometry saved. No quality grade assigned.")
        finally:
            server.shutdown()
            for book in books.values():
                book.archive.close()


if __name__ == "__main__":
    main()
