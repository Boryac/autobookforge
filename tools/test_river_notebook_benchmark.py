"""Synthetic no-LLM book: reviewed cover, openfolio, two openers and four authored structures."""
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from check_epub_asset_inventory import inventory
from export_reviewed_cover import load_accepted_cover
from prepare_procedural_asset_pack import prepare as pack
from prepare_registered_cover_pair import prepare as pair
from prepare_registered_figures import prepare_batch
from review_cover_candidates import review

TITLE = "河雾手记"
AUTHOR = "林青"
SCOPE = "合成样书，仅供本地版式校样"
CHAPTERS = ("第一章 雾渡", "第二章 叶脉", "第三章 渡口时刻", "第四章 对岸批注", "第五章 回岸")
LETTER = dict(chapter_index=0, date="十月初九，渡船开行前", salutation="阿芦：", paragraphs=[
    "我在渡口找到爷爷的水尺。木牌上那道被磨浅的刻痕，比今天的水面高出一指。",
    "若你先到对岸，请别急着开那只铁匣，等我把山路新长出的那片叶子带来。",
], signoff="青记")
CHAT = dict(chapter_index=1, turns=[
    dict(speaker="阿芦", message="你说的叶片，背面是不是有一条分开的细脉？", side="left"),
    dict(speaker="林青", message="是，叶尖朝北。我把它放在水尺的刻痕旁边。", side="right"),
    dict(speaker="阿芦", message="那就对了。铁匣盖上刻的是同一条河，不是两条路。", side="left"),
])
TIMELINE = dict(chapter_index=2, title="渡口值守簿", events=[
    dict(date_label="清晨", event="水尺露出第二道刻线，雾仍压在旧浮桥上。"),
    dict(date_label="午后", event="阿芦从铁匣中取出潮表。潮表最下方留着一格空白。"),
    dict(date_label="薄暮", event="两人将当天的水位和拆下的叶脉一起描进空格。"),
])
SIDENOTE = dict(chapter_index=3, paragraph="爷爷没有留下最后一班船的时刻，只在潮表边画了一个折回去的箭头。",
                note="这里的箭头指向潮表下一页的留白，不是去程或回程的船期。")
PROSE = "回岸时，船夫没有点灯。渡口的雾已经退到山腰，木牌上的新刻痕在暗处反而清楚。我把叶片夹回信页，让水尺留在原处。"
ART_CHOICES = (
    ("landscape", "river-mist-landscape", "雾渡远岸", "近岸疏松与远山之间留出浅河", "图一　渡口的雾河"),
    ("botanical", "botanical-engraving", "山野叶脉", "细叶脉分布在一枝弯曲枝条上", "图二　水尺旁的枝叶"),
)


def dump(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf8")
    return path


def pin(path):
    return sha256(path.read_bytes()).hexdigest()


def texts(block, selector):
    return [node.text for node in block.findall(selector)]


class RiverNotebookBenchmark(unittest.TestCase):
    def test_five_chapter_actual_local_epub(self):
        with TemporaryDirectory() as folder:
            self.verify(Path(folder))

    def verify(self, root):
        from autobookforge.core.authored_composition import load_authored_composition
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

        manifests = [("letter", LETTER), ("chat", CHAT), ("timeline", TIMELINE), ("sidenote", SIDENOTE)]
        raw = [
            [LETTER["date"], LETTER["salutation"], *LETTER["paragraphs"], LETTER["signoff"]],
            [field for turn in CHAT["turns"] for field in (turn["speaker"], turn["message"])],
            [TIMELINE["title"], *(field for e in TIMELINE["events"] for field in (e["date_label"], e["event"]))],
            [SIDENOTE["paragraph"], SIDENOTE["note"]], [PROSE],
        ]
        manuscript = root / "river-notebook.txt"
        manuscript.write_text(TITLE + "\n\n" + "\n\n".join(
            heading + "\n\n" + "\n".join(rows) for heading, rows in zip(CHAPTERS, raw, strict=True)), encoding="utf8")
        composition = dump(root / "composition.json", {"schema": "autobookforge.authored-composition.v1",
            "placements": [dict(kind=kind, chapter_title=CHAPTERS[i], selection=dump(root / (kind + ".json"), spec).name)
                           for i, (kind, spec) in enumerate(manifests)]})
        pack(dump(root / "pack-selection.json", {"schema": "autobookforge.procedural-asset-pack.v1", "scope": SCOPE,
             "assets": [dict(asset_id=key, preset=preset, label=label) for key, preset, label, _, _ in ART_CHOICES]}),
             "materials")
        media = root / "materials"
        registry = media / "registry.json"
        entries = json.loads(registry.read_bytes())["assets"]
        prepare_batch(registry, dump(media / "placements.json", {
            "schema": "autobookforge.registered-figure-placements.v1",
            "placements": [dict(asset_id=key, scope=SCOPE, chapter=i, chapter_title=CHAPTERS[i], alt=alt, caption=caption)
                           for i, (key, _, _, alt, caption) in enumerate(ART_CHOICES)],
        }), "openers.json")
        landscape = entries["landscape"]
        selection = dump(media / "cover-selection.json", dict(
            schema="autobookforge.registered-cover-pair.v1", asset_id="landscape", scope=SCOPE,
            source_sha256=landscape["png_sha256"], evidence_sha256=landscape["evidence_sha256"],
            title=TITLE, author=AUTHOR, panel_crop=[0, 0, 896, 420], width_mm="81.28", height_mm="130.048", target_ppi=300,
        ))
        pair(registry, selection.name, "covers")
        cover_dir = media / "covers"
        brief = cover_dir / "brief.json"
        preview = review(brief)
        self.assertIsNone(preview["human_record"])
        approved = next(row for row in preview["candidates"] if row["id"] == "full-width-panel")
        decision = dump(cover_dir / "decision.json", dict(
            schema="autobookforge.cover-decision.v1", brief_sha256=preview["brief_sha256"],
            candidate_id=approved["id"], candidate_sha256=approved["sha256"], decision="accept",
            reviewer="Synthetic benchmark operator", reason="Fixture deliberately uses the same river artwork on cover and chapter one.",
        ))
        checked = review(brief, decision=decision.name, output="review.json")
        self.assertFalse(checked["publication_approved"])
        cover, review_pin = load_accepted_cover(
            brief, decision.name, "review.json", SCOPE, expected_book={"title": TITLE, "author": AUTHOR})
        original = pin(manuscript)
        result = AutoBookPipeline(cache_dir=str(root / "cache")).run(str(manuscript), PipelineOptions(
            output_dir=str(root / "out"), formats=["epub"], title=TITLE, author=AUTHOR, language="zh-Hans",
            style="openfolio", authored_composition=load_authored_composition(composition),
            inline_figure=load_inline_figure(media / "openers.json"), cover=True, reviewed_cover=cover,
            llm=False, correct_level=0, font_embed="none", use_cache=False,
        ))
        self.assertTrue(result.success, result.message)
        self.assertTrue(result.epub_check["ok"])
        self.assertEqual(pin(manuscript), original)
        artifact = Path(result.output_files["epub"])
        members = [f"chap_{i:04d}.xhtml" for i in range(len(CHAPTERS))]
        with ZipFile(artifact) as archive:
            self.assertEqual(archive.read("EPUB/cover.png"), (cover_dir / approved["png"]).read_bytes())
            package = ET.fromstring(archive.read("EPUB/content.opf"))
            self.assertEqual(package.findtext(".//{*}metadata/{*}title"), TITLE)
            self.assertEqual(package.findtext(".//{*}metadata/{*}creator"), AUTHOR)
            manifest = {node.get("id"): node.get("href") for node in package.findall("{*}manifest/{*}item")}
            spine = [manifest[node.get("idref")] for node in package.findall("{*}spine/{*}itemref")]
            self.assertEqual(spine[0], "cover.xhtml")
            self.assertEqual([name for name in spine if name.startswith("chap_")], members)
            css = archive.read("EPUB/style/main.css")
            self.assertIn(b"Split opening gate", css)
            self.assertTrue(all(marker in css for marker in (b".abf-letter", b".abf-chat", b".abf-timeline", b".abf-sidenote")))
            chapters = [ET.fromstring(archive.read("EPUB/" + name)) for name in members]
            self.assertEqual([chapter.findtext(".//{*}h1") for chapter in chapters], list(CHAPTERS))
            nav = ET.fromstring(archive.read("EPUB/nav.xhtml"))
            chapter_links = [(link.get("href"), link.text) for link in nav.findall(".//{*}a")
                             if link.get("href", "").startswith("chap_")]
            self.assertEqual(chapter_links, list(zip(members, CHAPTERS, strict=True)))
            for i, (key, _, _, alt, caption) in enumerate(ART_CHOICES):
                opener = next(node for node in chapters[i].iter() if "abf-chapter-opener" in node.get("class", "").split())
                self.assertEqual([node.tag.split("}")[-1] for node in opener][:3], ["h1", "figure", "div"])
                figure, body = opener[1:3]
                self.assertEqual(body.get("class"), "chapter-body")
                self.assertEqual(figure.find("{*}img").get("alt"), alt)
                self.assertEqual(figure.findtext("{*}figcaption"), caption + " | " + entries[key]["credit"])
                src = figure.find("{*}img").get("src")
                self.assertEqual(archive.read("EPUB/" + src), (media / entries[key]["png"]).read_bytes())
            self.assertEqual(texts(chapters[0], ".//*[@class='abf-letter']//{*}p"), raw[0])
            turns = chapters[1].find(".//*[@class='abf-chat']")
            self.assertEqual([(turn.findtext(".//{*}strong"), turn.findtext(".//*[@class='abf-chat-message']"))
                              for turn in turns], [(turn["speaker"], turn["message"]) for turn in CHAT["turns"]])
            timeline = chapters[2].find(".//*[@class='abf-timeline']")
            self.assertEqual(timeline.findtext("{*}h2"), TIMELINE["title"])
            self.assertEqual([text for row in timeline.findall(".//*[@class='abf-timeline-pair']")
                              for text in (row.findtext("{*}span"), row.findtext("{*}p"))], raw[2][1:])
            sidenote = chapters[3].find(".//*[@class='abf-sidenote']")
            paragraph, aside = list(sidenote)
            self.assertEqual(paragraph.text.rstrip(), SIDENOTE["paragraph"])
            self.assertEqual(aside.findall("{*}p")[1].text, SIDENOTE["note"])
            source_link, return_link = paragraph.find(".//{*}a"), aside.find(".//{*}a")
            self.assertEqual(source_link.get("href"), "#" + aside.get("id"))
            self.assertEqual(return_link.get("href"), "#" + source_link.get("id"))
            self.assertIsNone(chapters[4].find(".//{*}figure"))
            self.assertEqual(texts(chapters[4], ".//*[@class='chapter-body']/{*}p"), [PROSE])
        report = inventory(artifact, registry, epub_sha256=pin(artifact), scope=SCOPE, cover_sha256=cover.sha256)
        self.assertEqual(report["status"], "CHECKED", report)
        self.assertFalse(report["publication_approved"])
        self.assertEqual(sorted(row["status"] for row in report["images"]),
                         ["CHECKED", "CHECKED", "SEPARATE-COVER-PIN"])
        return artifact, cover_dir / approved["png"], {"manuscript_sha256": original,
                "epub_sha256": pin(artifact), "review_receipt_sha256": review_pin, "inventory": report}
