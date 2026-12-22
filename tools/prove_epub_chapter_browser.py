"""Create bounded, offline Chromium width proofs for one explicit EPUB spine entry."""
from __future__ import annotations

import argparse
import base64
from hashlib import sha256
from html import escape, unescape
from io import BytesIO
import json
from pathlib import Path
import re
import secrets
import stat
import subprocess
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET
from zipfile import BadZipFile, ZipFile

from check_epub_stylesheet_links import HTML, OCF, OPF, local_path
from compare_epub_baseline import IMAGE_MAGIC, MAX_ARCHIVE, signature
from editorial_proposal import read_bounded, write_new
from validation_storage_budget import admit_proof


CHROME = Path(r"C:\Program Files\Google\Chrome\Application\chrome.exe")
ALLOWED = set(("body article aside nav main section header footer address div p blockquote span b strong i em u "
               "small s cite q abbr sup sub mark pre code h1 h2 h3 h4 h5 h6 br wbr hr img figure figcaption "
               "ul ol li dl dt dd table caption colgroup col thead tbody tfoot tr td th ruby rt rp a details summary").split())
VOID = {"br", "wbr", "hr", "img", "col"}
ATTRIBUTES = {"id", "class", "lang", "dir", "role", "alt", "width", "height", "colspan", "rowspan", "hidden", "aria-hidden"}
MEASURE = """
addEventListener('load', () => {
  const frame = document.querySelector('iframe');
  const doc = frame.contentDocument, root = doc.documentElement;
  const walker = doc.createTreeWalker(doc.body, 4);
  let tested = 0, visible = 0, more = false;
  for (let node; node = walker.nextNode();) {
    if (!node.nodeValue.trim()) continue;
    if (tested === 200) { more = true; break; }
    tested++;
    let element = node.parentElement, shown = true;
    for (let a = element; a; a = a.parentElement) {
      const rule = frame.contentWindow.getComputedStyle(a);
      if (rule.display === 'none' || rule.visibility !== 'visible' || Number(rule.opacity) === 0) { shown = false; break; }
    }
    const range = doc.createRange();
    range.selectNodeContents(node);
    if (shown && Array.from(range.getClientRects()).some(r => r.width > 0 && r.height > 0)) visible++;
  }
  const elements = doc.body.querySelectorAll('*');
  let computedBackgrounds = 0;
  for (let i = 0; i < Math.min(elements.length, 200); i++) {
    for (const pseudo of [null, '::before', '::after']) {
      const image = frame.contentWindow.getComputedStyle(elements[i], pseudo).backgroundImage;
      if (image.startsWith('url("data:image/')) computedBackgrounds++;
    }
  }
  document.querySelector('#abf-proof-result').textContent = JSON.stringify({
    viewport_width: frame.contentWindow.innerWidth,
    client_width: root.clientWidth,
    scroll_width: root.scrollWidth,
    horizontal_overflow: Math.max(0, root.scrollWidth - root.clientWidth),
    text_nodes_sampled: tested, text_nodes_with_visible_rect: visible, sample_truncated: more,
    computed_data_backgrounds: computedBackgrounds, background_sample_truncated: elements.length > 200
  });
});
"""


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


CSS_LITERAL_OR_COMMENT = re.compile(r"""\/\*.*?\*\/|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'""", re.DOTALL)
SIMPLE_CSS_IMAGE = re.compile(r"""url\(\s*(?:"([A-Za-z0-9_./-]+)"|'([A-Za-z0-9_./-]+)'|([A-Za-z0-9_./-]+))\s*\)\s*(?=[;}]|$)""", re.IGNORECASE)


def clean_css(content: str, image=None) -> str:
    require("<" not in content and "\x00" not in content, "unsupported CSS markup")
    skeleton = CSS_LITERAL_OR_COMMENT.sub(lambda m: " " * len(m.group()), content)
    require(not any(c in skeleton for c in ("\\", '"', "'"))
            and not re.search(r"@(?:import|font-face)\b|\b(?:image|image-set|cross-fade|element|paint)\s*\(", skeleton, re.IGNORECASE),
            "imports, escaped syntax or complex CSS image forms are unsupported")
    parts = []
    previous = 0
    for token in re.finditer(r"\burl\s*\(", skeleton, re.IGNORECASE):
        require(image is not None and re.search(r"(?:^|[;{])\s*background-image\s*:\s*$",
                                               skeleton[:token.start()], re.IGNORECASE) is not None,
                "only simple background-image URL declarations are supported")
        match = SIMPLE_CSS_IMAGE.match(content, token.start())
        require(match is not None, "unsupported CSS image path or declaration")
        ref = next(group for group in match.groups() if group is not None)
        parts.extend((content[previous:token.start()], f'url("{image(ref)}")'))
        previous = match.end()
    return "".join(parts) + content[previous:]

def frame_source(artifact: bytes, ordinal: int, with_css: bool, background_images: set | None = None) -> str:
    evidence = signature(artifact)
    require(type(ordinal) is int and 1 <= ordinal <= len(evidence), "spine ordinal is out of range")
    with ZipFile(BytesIO(artifact)) as archive:
        def member(name, cap=1024 * 1024):
            require(name is not None, "unsupported local member")
            item = archive.getinfo(name)
            require(item.file_size <= cap and not stat.S_ISLNK(item.external_attr >> 16), "proof input member size or type")
            with archive.open(item) as stream:
                data = stream.read(cap + 1)
            require(len(data) <= cap, "proof input exceeds read budget")
            return data

        container = ET.fromstring(member("META-INF/container.xml", 64 * 1024))
        package_path = container.find(f"{OCF}rootfiles/{OCF}rootfile").get("full-path")
        package_path = local_path("", package_path)
        package = ET.fromstring(member(package_path))
        items = package.findall(f"{OPF}manifest/{OPF}item")
        item_by_id = {item.get("id"): item for item in items}
        spine = package.findall(f"{OPF}spine/{OPF}itemref")
        chapter = item_by_id[spine[ordinal - 1].get("idref")]
        chapter_path = local_path(package_path, chapter.get("href", ""))
        entries = {}
        for item in items:
            path = local_path(package_path, item.get("href", ""))
            if path:
                entries.setdefault(path, []).append(item.get("media-type"))

        def media_type(path):
            choices = entries.get(path, [])
            return choices[0] if len(choices) == 1 else None

        embedded = 0

        def data_image(base, ref, *, background=False):
            nonlocal embedded
            path = local_path(base, ref)
            media = media_type(path)
            require(media in IMAGE_MAGIC, "CSS/image reference must be a unique manifested local PNG/JPEG")
            img = member(path)
            embedded += len(img)
            require(img.startswith(IMAGE_MAGIC[media]) and embedded <= 2 * 1024 * 1024, "image format or proof budget")
            if background and background_images is not None:
                background_images.add((media, sha256(img).hexdigest()))
            return f"data:{media};base64,{base64.b64encode(img).decode('ascii')}"
        tree = ET.fromstring(member(chapter_path))
        css = []
        if with_css:
            for sheet in tree.findall(f"{HTML}head/{HTML}link"):
                if "stylesheet" not in sheet.get("rel", "").lower().split():
                    continue
                path = local_path(chapter_path, sheet.get("href", ""))
                require(media_type(path) == "text/css" and len(css) < 8, "unsupported stylesheet reference or count")
                css.append(clean_css(member(path, 128 * 1024).decode("utf-8-sig"),
                                     lambda ref: data_image(path, ref, background=True)))
            for inline in tree.findall(f"{HTML}head/{HTML}style"):
                require(len(css) < 8 and len(inline.text or "") <= 128 * 1024, "stylesheet budget")
                css.append(clean_css(inline.text or "", lambda ref: data_image(chapter_path, ref, background=True)))

        def safe(node, depth=0):
            kind = node.tag.removeprefix(HTML)
            require(kind in ALLOWED and depth < 64, "element outside static proof scope")
            attrs = {name: val for name, val in node.attrib.items() if name in ATTRIBUTES}
            if kind == "details" and "open" in node.attrib:
                attrs["open"] = "open"
            if kind == "th" and node.get("scope") in {"row", "col", "rowgroup", "colgroup"}:
                attrs["scope"] = node.get("scope")
            if with_css and node.get("style"):
                attrs["style"] = clean_css(node.get("style"), lambda ref: data_image(chapter_path, ref, background=True))
            if kind == "img":
                attrs["src"] = data_image(chapter_path, node.get("src", ""))
            start = "<" + kind + "".join(f' {name}="{escape(val, quote=True)}"' for name, val in attrs.items()) + ">"
            if kind in VOID:
                return start
            return start + escape(node.text or "") + "".join(safe(child, depth + 1) + escape(child.tail or "")
                                                               for child in node) + f"</{kind}>"

        body = safe(tree.find(f"{HTML}body"))
        language = escape(tree.get("lang", ""), quote=True)
        direction = escape(tree.get("dir", ""), quote=True)
        return (f'<!doctype html><html lang="{language}" dir="{direction}"><head><meta charset="utf-8">'
                + "".join(f"<style>{item}</style>" for item in css) + "</head>" + body + "</html>")


def shell_document(frame: str, width: int) -> str:
    nonce = secrets.token_hex(16)
    return (
        "<!doctype html><meta charset=utf-8>"
        "<meta http-equiv=Content-Security-Policy content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'; "
        f"script-src 'nonce-{nonce}'; frame-src 'self' about:; connect-src 'none'; form-action 'none'; base-uri 'none'\">"
        "<style>body{margin:0}iframe{border:0;display:block}pre{display:none}</style>"
        f'<iframe width="{width}" height="600" sandbox="allow-same-origin" srcdoc="{escape(frame, quote=True)}"></iframe>'
        f'<pre id="abf-proof-result"></pre><script nonce="{nonce}">{MEASURE}</script>'
    )


def browser_proof(path: Path, chrome: Path, ordinal: int, output: Path, *, proof_root: Path | None = None) -> dict:
    if proof_root is not None:
        admit_proof(proof_root, output)
    artifact = read_bounded(path, MAX_ARCHIVE)
    background_images = set()
    frames = {css: frame_source(artifact, ordinal, css, background_images) for css in (True, False)}
    require(chrome.is_file() and not output.exists(), "choose installed Chrome and a fresh proof directory")
    if output.parent.as_posix().startswith("//"):
        raise ValueError("proof directory must be local")
    flag_set = [
        "--headless", "--disable-gpu", "--no-first-run", "--disable-extensions", "--disable-component-update",
        "--disable-sync", "--no-default-browser-check", "--disable-background-networking", "--disable-crash-reporter",
        "--proxy-server=http://127.0.0.1:9", "--proxy-bypass-list=<-loopback>",
        "--host-resolver-rules=MAP * ~NOTFOUND", "--virtual-time-budget=1500", "--dump-dom",
    ]
    result = {"kind": "epub-chapter-static-browser-proof-v1", "epub_sha256": sha256(artifact).hexdigest(),
              "spine_ordinal": ordinal, "embedded_css_images": sorted(background_images), "cases": []}
    images = {}
    with TemporaryDirectory(prefix=".abf-browser-proof-", dir=output.parent) as scratch:
        root = Path(scratch)
        for width in (320, 778):
            for css in (True, False):
                label = f"{width}-css-{'on' if css else 'off'}"
                page, shot = root / (label + ".html"), root / (label + ".png")
                page.write_text(shell_document(frames[css], width), encoding="utf-8")
                done = subprocess.run([str(chrome.resolve()), *flag_set, f"--user-data-dir={root/'profile'}",
                                       f"--window-size={max(500, width + 20)},640", f"--screenshot={shot}",
                                       page.as_uri()], capture_output=True, timeout=25, check=False)
                require(done.returncode == 0 and shot.is_file(), "Chromium did not capture proof")
                match = re.search(rb'<pre id="abf-proof-result">([^<]+)</pre>', done.stdout)
                require(match is not None, "Chromium did not return viewport measurements")
                observed = json.loads(unescape(match.group(1).decode("utf-8")))
                result["cases"].append({"requested_width": width, "css_enabled": css,
                                        "screenshot": shot.name, **observed})
                images[shot.name] = read_bounded(shot, 2 * 1024 * 1024)
    output.mkdir()  # existing directory is never reused
    for filename, blob in images.items():
        write_new(output / filename, blob)
    write_new(output / "report.json", (json.dumps(result, indent=2) + "\n").encode("utf-8"))
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("epub", type=Path)
    parser.add_argument("spine_ordinal", type=int, help="1-based, counting all declared spine entries")
    parser.add_argument("output", type=Path, help="new local proof directory")
    parser.add_argument("--chrome", type=Path, default=CHROME, help="installed Chromium executable")
    parser.add_argument("--proof-root", type=Path, help="explicit dedicated validation root; preflight 2 GiB retained, 8 GiB free, 128 MiB estimate")
    args = parser.parse_args()
    try:
        browser_proof(args.epub, args.chrome, args.spine_ordinal, args.output, proof_root=args.proof_root)
    except (OSError, ValueError, KeyError, ET.ParseError, BadZipFile, subprocess.TimeoutExpired) as error:
        print(f"Static browser proof unavailable: {error}")
        return 2
    print("Captured measurements and four images for manual review; no quality verdict.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
