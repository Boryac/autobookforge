"""Prepare a small local, exact EPUB chapter preview gallery, not a visual verdict."""
import argparse
from hashlib import sha256
from html import escape
from io import BytesIO
import json
from pathlib import Path
import re
import secrets
from zipfile import ZipFile

from autobookforge.core.epub_builder import STYLE_LABELS, STYLE_ALIASES
from editorial_proposal import read_bounded, write_new
from prove_epub_chapter_browser import frame_source
from target_storage_status import ordinary_root

MAX_BOARD = 8 * 1024 * 1024
MAX_EPUB = 32 * 1024 * 1024
STYLES = Path(__file__).absolute().parent.parent / "src" / "autobookforge" / "styles"
SHA = re.compile(r"[0-9a-f]{64}")


def unique(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError("duplicate manifest field")
    return result


def local_member(root, path):
    path = Path(path).absolute()
    if not path.is_relative_to(root):
        raise ValueError("file is outside the explicitly selected validation root")
    ordinary_root(path.parent)
    return path


def gallery(rows, *, whole_book=False):
    nonce = secrets.token_hex(16)
    payload = json.dumps(rows, ensure_ascii=True, separators=(",", ":")).replace("<", r"\u003c")
    options = "".join(f'<option value="{i}">{escape(row["label"])} · {escape(row["style"])}</option>'
                      for i,row in enumerate(rows))
    heading="AutoBookForge · 整书静态校样" if whole_book else "AutoBookForge · 版式校样"
    description=("从同一确切 EPUB 按 spine 顺序逐页查看；仅静态文档视图，不代表实际分页、视觉或出版验收。"
                 if whole_book else "这些是从精确候选 EPUB 提取的静态章节预览，不是截图、真实读器或出版验收。当前一页仅加载一节。")
    chooser="书内文档" if whole_book else "样式"
    status="确切整书归档 · 尚未人工验收" if whole_book else "当前样式 CSS 已核对 · 尚未人工验收"
    # Only one inert document is loaded at a time; there is no automatic font,
    # image, network, script, publication, or print verification.
    doc = f"""<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-{nonce}'; frame-src about: 'self'; img-src data:; connect-src 'none'; form-action 'none'; base-uri 'none'">
<title>AutoBookForge · EPUB 候选校样</title>
<style>body{{margin:0;background:#f3f3f1;color:#202523;font:16px/1.65 system-ui,sans-serif}} header{{max-width:900px;margin:auto;padding:24px 18px 12px}} h1{{font-size:24px;margin:0}} p{{margin:.45em 0}} label{{display:inline-flex;align-items:center;gap:.4em;margin:.5em .8em .5em 0}} select{{font:inherit;padding:.3em .5em;border:1px solid #aab3ad;border-radius:6px;background:white;color:#202523}} iframe{{display:block;width:min(100%,778px);height:70vh;border:1px solid #aab3ad;background:white;margin:0 auto 24px}} code{{font-size:12px;overflow-wrap:anywhere}} #evidence{{font-size:14px}}</style>
<header><h1>{heading}</h1><p>{description}</p>
<label>版式 <select id="style">{options}</select></label><label>宽度 <select id="width"><option>778</option><option>320</option></select> px</label><label><input id="css" type="checkbox" checked> 样式开启</label>
<p id="evidence"></p><code id="digest"></code></header><iframe title="选定 EPUB 章节静态校样" id="frame" sandbox></iframe>
<script id="rows" type="application/json">{payload}</script>
<script nonce="{nonce}">const rows=JSON.parse(document.getElementById('rows').textContent);
const get=id=>document.getElementById(id);function show(){{const row=rows[Number(get('style').value)];get('frame').srcdoc=row[get('css').checked?'css_on':'css_off'];get('frame').style.width='min(100%,'+get('width').value+'px)';get('evidence').textContent='Spine '+row.spine_ordinal+' · {status}';get('digest').textContent='EPUB SHA-256 '+row.sha256;}}for(const id of ['style','css','width'])get(id).addEventListener('change',show);show();</script>
</html>"""
    return doc.encode("utf8")


def build_board(root, manifest, output):
    root = ordinary_root(root)
    manifest, output = local_member(root, manifest), local_member(root, output)
    if manifest.suffix.lower() != ".json" or output.suffix.lower() != ".html" or output.exists() or output.is_symlink():
        raise ValueError("use a local JSON and a new local HTML file")
    data = json.loads(read_bounded(manifest, 32 * 1024).decode("utf8"), object_pairs_hook=unique)
    if (not isinstance(data, dict) or data.keys() != {"schema","entries"}
            or data["schema"] != "autobookforge.layout-preview-board.v1"
            or not isinstance(data["entries"], list) or not 2 <= len(data["entries"]) <= 16):
        raise ValueError("need 2–16 exact style samples")
    rows, seen, total = [], set(), 0
    for item in data["entries"]:
        if (not isinstance(item,dict) or item.keys() != {"style","file","sha256","spine_ordinal"}
                or not isinstance(item["style"],str) or item["style"] not in STYLE_LABELS
                or item["style"] in seen or not isinstance(item["file"],str)
                or not isinstance(item["sha256"],str) or not SHA.fullmatch(item["sha256"])
                or type(item["spine_ordinal"]) is not int or item["spine_ordinal"] < 1):
            raise ValueError("each style must have a unique exact pinned EPUB and spine ordinal")
        rel = Path(item["file"])
        if rel.is_absolute() or rel.drive or any(x in ("..",".") for x in rel.parts) or rel.suffix.lower() != ".epub":
            raise ValueError("only exact relative EPUB files are supported")
        artifact = read_bounded(local_member(root, root/rel), MAX_EPUB)
        if sha256(artifact).hexdigest() != item["sha256"]:
            raise ValueError("EPUB pin changed")
        style = item["style"]
        expected = (STYLES/STYLE_ALIASES[style]).read_text(encoding="utf8").strip()
        with ZipFile(BytesIO(artifact)) as archive:
            info = archive.getinfo("EPUB/style/main.css")
            if info.file_size > 256 * 1024 or expected not in archive.read(info).decode("utf8"):
                raise ValueError("artifact does not contain the current selected style CSS")
        row={"style":style,"label":STYLE_LABELS[style],"sha256":item["sha256"],"spine_ordinal":item["spine_ordinal"],
             "css_on":frame_source(artifact,item["spine_ordinal"],True),
             "css_off":frame_source(artifact,item["spine_ordinal"],False)}
        total += len(row["css_on"].encode("utf8")) + len(row["css_off"].encode("utf8"))
        if total > MAX_BOARD:
            raise ValueError("board source exceeds the bounded preview size")
        rows.append(row)
        seen.add(style)
    out=gallery(rows)
    if len(out)>MAX_BOARD:
        raise ValueError("serialized preview exceeds the 8 MiB board budget")
    write_new(output,out)
    return {"styles":[row["style"] for row in rows],"board_sha256":sha256(out).hexdigest(),"bytes":len(out),
            "visual_verified":False,"publication_approved":False}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("root","manifest","output"):
        parser.add_argument(name,type=Path)
    args=parser.parse_args()
    try:
        print(json.dumps(build_board(**vars(args)),ensure_ascii=True))
    except (OSError,ValueError,KeyError,RuntimeError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
