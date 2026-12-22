from hashlib import sha256
import json
import re
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from _arch_alley import ARCH_CREDIT
from autobookforge.core.authored_chat import load_authored_chat
from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from make_chapter_texture import render_texture

SOURCE = Path(__file__).resolve().parents[1] / "docs" / "TALESCHAT-SOUND-ARCHIVE.txt"
STYLES = ("taleschat", "literary")
ARCH = "11fcd4c696e720536f6d685c1eefc74fc7061fcf4c3cfc81b87261c961ecdd91"
ALT = "石拱门外，一道人影面朝窄巷和亮着橘色灯光的窗户。"
CAPTION = f"图一：夜雨后的石拱门（虚构声档地点）。 | {ARCH_CREDIT}"


def proof(root):
    original = SOURCE.read_bytes()
    source = root / "sound-archive.txt"
    source.write_bytes(original)
    rows = [line.strip() for line in original.decode("utf-8").splitlines() if line.strip()]
    turns = [{"speaker": rows[i], "message": rows[i+1],
              "side": "left" if i % 4 == 3 else "right"} for i in range(3,15,2)]
    def spec(name, data):
        path = root / name
        path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        return path
    chat_path = spec("authored-chat.json", {"chapter_index": 0, "turns": turns})
    image = render_texture("alley-through-arch")
    assert sha256(image).hexdigest() == ARCH
    art = root / "alley-through-arch.png"
    art.write_bytes(image)
    figure_path = spec("figure.json", {"chapter_index": 0, "chapter_title": rows[1],
        "placement": "chapter_opener", "png": art.name, "sha256": ARCH, "alt": ALT, "caption": CAPTION})
    chat, figure = load_authored_chat(chat_path), load_inline_figure(figure_path)
    pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))
    books = {}
    for style in STYLES:
        result = pipeline.run(str(source), PipelineOptions(output_dir=str(root / style),
            style=style, cover=False, llm=False, correct_level=0, font_embed="none",
            use_cache=False, authored_chat=chat, inline_figure=figure, page_ornament="none"))
        assert result.success and result.epub_check["ok"], result.message
        books[style] = Path(result.output_files["epub"])

    with ZipFile(books[STYLES[0]]) as candidate, ZipFile(books[STYLES[1]]) as control:
        assert candidate.namelist() == control.namelist()
        same = [name for name in candidate.namelist() if candidate.read(name) == control.read(name)]
        diff = [name for name in candidate.namelist() if name not in same]
        opf_time_only = "EPUB/content.opf" in diff
        if opf_time_only:
            pattern = rb'(<meta property="dcterms:modified">)[0-9TZ:\-]+(</meta>)'
            left, n_left = re.subn(pattern, rb"\1TIMESTAMP\2", candidate.read("EPUB/content.opf"))
            right, n_right = re.subn(pattern, rb"\1TIMESTAMP\2", control.read("EPUB/content.opf"))
            assert n_left == n_right == 1 and left == right
            diff.remove("EPUB/content.opf")
        assert diff == ["EPUB/style/main.css"], diff
        assert candidate.read("EPUB/images/figure-001.png") == image
        first = ET.fromstring(candidate.read("EPUB/chap_0000.xhtml"))
        body = first.find(".//*[@class='chapter-body']")
        figure = first.find(".//{*}figure")
        assert figure.find("{*}img").get("alt") == ALT and figure.find("{*}figcaption").text == CAPTION
        dialogue = body.find(".//*[@class='abf-chat']")
        assert len(dialogue) == 6
        for node, turn in zip(dialogue, turns, strict=True):
            assert node.get("class") == f"abf-chat-{turn['side']}"
            assert node.find(".//{*}strong").text == turn["speaker"]
            assert node.find(".//*[@class='abf-chat-message']").text == turn["message"]
        xml = candidate.read("EPUB/chap_0000.xhtml")
        assert xml.index(b"<figure") < xml.index(rows[2].encode()) < xml.index(b'<ol class="abf-chat"') < xml.index(rows[15].encode())
        for idx, start in ((1,17),(2,20)):
            ordinary = candidate.read(f"EPUB/chap_{idx:04}.xhtml")
            assert b"abf-chat" not in ordinary and b"figure-001.png" not in ordinary
            assert all(row.encode() in ordinary for row in rows[start:start+2])
        css = {style: archive.read(diff[0]) for style, archive in zip(STYLES, (candidate,control), strict=True)}
        marker = b".chapter-body .abf-chat .abf-chat-right .abf-chat-card"
        assert marker in css["taleschat"] and marker not in css["literary"]
        assert b"@container abf-chat-measure (min-width:28em)" in css["taleschat"]
        assert b"padding:min(.62em,12px) min(.78em,14px) min(.74em,14px);" in css["taleschat"]
    record = {"source_sha256": sha256(original).hexdigest(), "original_art_sha256": ARCH,
              "authored_chat_sha256": sha256(chat_path.read_bytes()).hexdigest(),
              "figure_manifest_sha256": sha256(figure_path.read_bytes()).hexdigest(),
              "active_chapter": 0, "ordinary_chapters": [1,2], "exact_explicit_turns": len(turns),
              "same_payload_members": same, "differing_members": diff, "opf_wall_clock_delta": opf_time_only,
              "native_structure_ok": True,
              "styles": {style: {"artifact_sha256": sha256(book.read_bytes()).hexdigest(),
                                 "main_css_sha256": sha256(css[style]).hexdigest()} for style,book in books.items()},
              "browser_verified": False, "device_verified": False, "publication_approved": False}
    spec("structure-evidence.json", record)
    return books, record


class TalesChatSoundArchiveTest(unittest.TestCase):
    def test_independent_sound_archive_pair_has_only_css_delta(self):
        with TemporaryDirectory() as tmp:
            _, record = proof(Path(tmp))
            self.assertEqual(record["exact_explicit_turns"], 6)
            self.assertEqual(record["differing_members"], ["EPUB/style/main.css"])
            self.assertFalse(record["publication_approved"])
