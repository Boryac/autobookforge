"""Opt-in witness using exact already acquired local assets; never bundles them."""

from base64 import b64encode
from io import BytesIO
from hashlib import sha256
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api.artifact_spine import inspect_epub_spine
from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.chapter_watermark import load_chapter_watermark
from autobookforge.core.figure_index import (
    FIGURE_INDEX_PATH, FIGURE_INDEX_RETURN_LABEL, FIGURE_INDEX_SCHEMA, FIGURE_INDEX_TITLE, load_figure_index,
)
from autobookforge.core.fonts import FontRegistry
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from prepare_asset_derivatives import prepare as derive
from prepare_registered_figure import read_regular
from prepare_registered_figures import prepare_batch


SCOPE = "Synthetic classical layout comparison only; no publication"
PICKS = (
    ("fan", "museum-ink-art-intake", "met-ren-xun-fan.jpg", "met-ren-xun-fan.notice.json",
     "c661069b08bdb42704ca0f5e3d98660e006d6e4d149428b6f66ef1634a540039",
     "2909fec35663d311c7e36ea72e46dea858f31f86742e705846f3f06e16788b01", (920, 450), "fit"),
    ("rain", "museum-ink-art-intake", "met-wang-hui-after-rain.jpg", "met-wang-hui-after-rain.notice.json",
     "3b8940885e4d464e60659b32a4b9355aad8cb34600484adf3ccd7c72d9348cfe",
     "bad4743e50e7661e4c09d954796aba4f7949fe124bd38110188736853a0b7404", (510, 740), "fit"),
    ("bamboo", "museum-ink-art-intake", "cma-ink-bamboo.jpg", "cma-ink-bamboo.notice.json",
     "f9b91e3df5a4b5444c0b6789b8ecdc055c43c5596bee02ea9fe99b7c163a7dd7",
     "c3666b97953a90189ee502dd34b33b44c4aac516d698b1868f4c7d47533dadd1", (510, 740), "fit"),
    ("paper", "ambientcg-paper-005-006", "Paper005_1K-JPG_Color.jpg", "Paper005.notice.json",
     "128d5ba17844798610b14e66f98970edc575afde388dccec33e1ff1c082abfe1",
     "8b7318680d445febb35cc065337f09b5969c1591a2a9d1df1de49d9e6f3cebe9", (320, 320), "grayscale-fit"),
)
STUDY = (
    ("扇里留白", "扇面展开以后，鸟停在石上，花枝仅从一侧伸出。先看哪一处没有着墨，再看扇缘如何把这些空处连成一个完整的形状。",
     "把视线沿扇边移动，画里的枝叶彼此呼应，却没有填满四周。留白不是遗漏，它让鸟与石之间的距离显得更从容。"),
    ("雨后山路", "雨停之后，溪水旁的石径时明时暗。先沿水面认出近处的石块，再顺着淡墨的湿痕看山势如何由近转远。",
     "画幅虽窄，山并不逼近纸边。落款、印记和上下留空一起给纵长构图定下节奏，远处的淡墨不必用文字填满。"),
    ("墨竹与纸", "由下往上看墨竹，浓处先立住枝骨，细叶再从留空处向外伸展。纸面不与墨色竞争，明暗在一笔之内已有转折。",
     "把图与章头的纸纹分开看。图要留足整幅空间，题签才可以试用低对比度的浅纸衬；长文仍留在干净的底面。"),
)
ALTS = ("横展的扇面上，花枝从一侧伸出，一只鸟停在岩石上。", "纵向墨色山水，溪流和石径向层叠远山延伸。",
        "窄幅墨竹，细枝带叶，如从浅色空处伸出。")
CAPTIONS = ("扇缘和未着墨处都保留。", "在石径观察之后停下来，看近远山势。", "由枝骨读到叶尖，保留两侧留白。")


def pin(raw):
    return sha256(raw).hexdigest()


def json_file(directory, name, item):
    path = directory / name
    path.write_text(json.dumps(item, ensure_ascii=False, indent=2), encoding="utf8")
    return path


@unittest.skipUnless(os.environ.get("ABF_CLASSICAL_VISUAL_INTAKE"), "Explicit previously acquired public asset intake required")
class ClassicalOpenAssetEditionsTest(unittest.TestCase):
    def test_three_exact_figures_and_separate_low_contrast_paper_chapter(self):
        intake = Path(os.environ["ABF_CLASSICAL_VISUAL_INTAKE"])
        with TemporaryDirectory(prefix="abf-classical-synthetic-") as session:
            d = Path(session)
            notices, plan, sources = {}, [], []
            for key, subdir, filename, notice, original_pin, notice_pin, bounds, operation in PICKS:
                source_file, notice_file = intake / subdir / filename, intake / subdir / notice
                original, source_note = read_regular(source_file, 4 * 1024**2), read_regular(notice_file, 16 * 1024)
                self.assertEqual((pin(original), pin(source_note)), (original_pin, notice_pin))
                sources.extend(((source_file, original_pin), (notice_file, notice_pin)))
                metadata = json.loads(source_note)
                self.assertFalse(metadata["publication_approved"])
                if key == "paper":
                    self.assertEqual(metadata["license"], "CC0 1.0 Universal")
                elif key == "bamboo":
                    self.assertEqual(metadata["official_rights"]["share_license_status"], "CC0")
                else:
                    self.assertIs(metadata["official_rights"]["isPublicDomain"], True)
                notices[key] = metadata, source_note
                (d / filename).write_bytes(original)
                plan.append({"source": filename, "source_sha256": original_pin, "operation": operation,
                             "fit_box": list(bounds), "output": f"{key}.png"})
            receipt = derive(json_file(d, "fit.json", {"schema": "autobookforge.asset-derivatives.v1", "assets": plan}), "assets")
            self.assertFalse(receipt["publication_approved"])
            for asset, item in zip(receipt["assets"], PICKS, strict=True):
                self.assertEqual(asset["source_sha256"], item[4])
                self.assertNotIn("crop", asset)
                self.assertEqual(asset["operation"], item[-1])
                sw, sh = asset["source_size"]
                dw, dh = asset["resize"]
                self.assertLessEqual(abs(dw * sh - dh * sw), max(sw, sh) / 2)
            folder = d / "assets"
            entries = {}
            for asset in receipt["assets"]:
                key = Path(asset["output"]).stem
                metadata, notice = notices[key]
                source_note = folder / f"{key}-source.json"
                source_note.write_bytes(notice)
                if key == "paper":
                    label = "Paper005 / ambientCG"
                    credit = f"{label} | CC0 1.0 | {metadata['asset_page']}"
                else:
                    label = metadata["title"]
                    rights = "CC0" if key == "bamboo" else "Public Domain"
                    credit = f"{metadata['museum']} | {metadata['accession']} | {metadata['credit']} | {rights} | {metadata['object_page']}"
                entries[key] = {"png": asset["output"], "png_sha256": asset["derivative_sha256"],
                                "evidence": source_note.name, "evidence_sha256": pin(notice),
                                "source_label": label, "credit": credit, "human_use_scope": SCOPE}
            registry = json_file(folder, "registry.json", {"schema": "autobookforge.local-assets.v1", "assets": entries})
            source = d / "three-studies.txt"
            numeral = ("一", "二", "三")
            source.write_text("\n\n".join(line for i, (title, text, after) in enumerate(STUDY)
                              for line in (f"第{numeral[i]}章 {title}", text, after)), encoding="utf8")
            pipeline = AutoBookPipeline(cache_dir=str(d / "cache"))
            options = dict(title="器物、山雨与墨竹", author="合成试样", cover=False, correct_level=0,
                           use_cache=False, font_embed="none", page_ornament="none")
            baseline = pipeline.run(str(source), PipelineOptions(output_dir=str(d / "baseline"), style="guoxue", **options))
            self.assertTrue(baseline.success, baseline.message)
            raw_base = Path(baseline.output_files["epub"]).read_bytes()
            selected = [item for item in inspect_epub_spine(raw_base, pin(raw_base))["spine"]
                        if any(item["title"].endswith(title) for title, _, _ in STUDY)]
            self.assertEqual(len(selected), 3)
            titles = [item["title"] for item in selected]
            placements = [dict(asset_id=key, scope=SCOPE, chapter=i, alt=ALTS[i], caption=CAPTIONS[i], **(
                {"chapter_title": titles[0]} if i == 0 else {"anchor": STUDY[i][1]}))
                          for i, key in enumerate(("fan", "rain", "bamboo"))]
            placed = prepare_batch(registry, json_file(folder, "placements.json", {
                "schema": "autobookforge.registered-figure-placements.v1", "placements": placements}), "figures.json")
            self.assertFalse(placed["publication_approved"])
            figures = load_inline_figure(folder / "figures.json")
            paper_row = dict(chapter_index=2, chapter_title=titles[2], png=entries["paper"]["png"],
                             sha256=entries["paper"]["png_sha256"], credit=entries["paper"]["credit"])
            paper = load_chapter_watermark(json_file(folder, "paper-header.json", paper_row))

            illustrated = pipeline.run(str(source), PipelineOptions(output_dir=str(d / "illustrated"), style="guoxue",
                                       inline_figure=figures, **options))
            self.assertTrue(illustrated.success, illustrated.message)
            self.assertTrue(illustrated.epub_check["ok"], illustrated.epub_check)
            illustrated_path = Path(illustrated.output_files["epub"])
            with ZipFile(illustrated_path) as book, ZipFile(Path(baseline.output_files["epub"])) as control:
                self.assertEqual(book.read("EPUB/nav.xhtml"), control.read("EPUB/nav.xhtml"))
                self.assertTrue(all(not member.endswith((".jpg", ".notice.json")) for member in book.namelist()))
                for index, name in enumerate(("fan", "rain", "bamboo")):
                    member = f"EPUB/chap_{index:04d}.xhtml"
                    dom = ET.fromstring(book.read(member))
                    old = ET.fromstring(control.read(member))
                    before = [para.text for para in old.findall(".//*[@class='chapter-body']/{*}p")]
                    after = [para.text for para in dom.findall(".//*[@class='chapter-body']/{*}p")]
                    self.assertEqual(after, before)
                    figure, = dom.findall(".//{*}figure")
                    image = figure.find("{*}img")
                    self.assertEqual(image.get("alt"), ALTS[index])
                    self.assertEqual(figure.findtext("{*}figcaption"), CAPTIONS[index] + " | " + entries[name]["credit"])
                    self.assertEqual(book.read("EPUB/" + image.get("src")), (folder / entries[name]["png"]).read_bytes())
                    if index:
                        flow = list(dom.find(".//*[@class='chapter-body']"))
                        self.assertEqual(flow[flow.index(figure) - 1].text, STUDY[index][1])
                    else:
                        wrapper = next(node for node in dom.iter() if "abf-chapter-opener" in node.get("class", "").split())
                        self.assertLess(list(wrapper).index(figure), list(wrapper).index(dom.find(".//*[@class='chapter-body']")))

            blocked = pipeline.run(str(source), PipelineOptions(output_dir=str(d / "held"), style="guoxue",
                                    inline_figure=figures, chapter_watermark=paper, **options))
            self.assertFalse(blocked.success)
            self.assertFalse(blocked.output_files)
            paper_edition = pipeline.run(str(source), PipelineOptions(output_dir=str(d / "paper"), style="classic",
                                          chapter_watermark=paper, **options))
            self.assertTrue(paper_edition.success, paper_edition.message)
            self.assertTrue(paper_edition.epub_check["ok"], paper_edition.epub_check)
            with ZipFile(paper_edition.output_files["epub"]) as book:
                watercolor, = [name for name in book.namelist() if name.startswith("EPUB/images/chapter-watermark")]
                self.assertEqual(book.read(watercolor), (folder / "paper.png").read_bytes())
                self.assertNotIn(b'abf-chapter-watermark', book.read("EPUB/chap_0000.xhtml"))
                self.assertNotIn(b'abf-chapter-watermark', book.read("EPUB/chap_0001.xhtml"))
                ink = ET.fromstring(book.read("EPUB/chap_0002.xhtml"))
                header = ink.find(".//{*}header[@class='abf-chapter-watermark']")
                self.assertEqual(header.findtext("{*}p"), entries["paper"]["credit"])
                self.assertIsNone(header.find(".//*[@class='chapter-body']"))
                self.assertIn(b"opacity: 0.32", book.read("EPUB/style/main.css"))
            print(f"illustrated EPUB {illustrated_path.stat().st_size} B, paper edition {Path(paper_edition.output_files['epub']).stat().st_size} B")
            if os.environ.get("ABF_CLASSICAL_SERIF_INTAKE"):
                self._indexed_edition(d, pipeline, source, titles, figures, options, illustrated_path)
            if os.environ.get("ABF_CLASSICAL_PRINT_PROOF"):
                self._print_one_plate(d, illustrated_path, selected[0], registry)
            for path, expected in sources:
                self.assertEqual(pin(read_regular(path, 4 * 1024**2)), expected)

    def _indexed_edition(self, directory, pipeline, source, titles, figures, options, illustrated_path):
        from fontTools.ttLib import TTFont

        intake = Path(os.environ["ABF_CLASSICAL_SERIF_INTAKE"])
        font = intake / "SourceHanSerifCN-Regular.otf"
        ofl = intake / "source-han-serif-2.003R-OFL.txt"
        font_pin = "3754ea669c530e2473354f8f6d9f79680a44d7e26ec7d00eeabee4a7e0753c5d"
        notice_pin = "9ff5bb567e1b92c801fc1069e5fbf992ff8efccacb9db94e5959a5b3ba9bb903"
        self.assertEqual(pin(read_regular(font, 12 * 1024**2)), font_pin)
        notice = read_regular(ofl, 8 * 1024)
        self.assertEqual(pin(notice), notice_pin)
        font_id = "source-han-serif-cn-regular"
        registry = FontRegistry(intake, {
            "discovery": {"roots": [str(intake)]},
            "fonts": [{"id": font_id, "file": font.name}],
            "roles": {"note": font_id},
            "notice_evidence": {"note": {
                "font_id": font_id, "source_sha256": font_pin,
                "notice_path": str(ofl), "notice_sha256": notice_pin,
            }},
        })
        specs = figures.figures
        picks = (specs[0], specs[2])
        selection = load_figure_index(json_file(directory, "indexed-edition.json", {
            "schema": FIGURE_INDEX_SCHEMA, "entries": [
                {"chapter_index": item.chapter_index, "png_sha256": item.sha256,
                 "alt": item.alt, "caption": item.caption} for item in picks
            ],
        }))
        baseline = source.read_bytes()
        opts = PipelineOptions(output_dir=str(directory / "indexed-seriftest"), style="guoxue",
                               inline_figure=figures, figure_index=selection,
                               **{**options, "cover": True, "cover_style": "folio", "font_embed": "full",
                                  "font_format": "ttf", "font_subset": True})
        # Only locate the isolated registry and cache here. Subsetting/export remain production code.
        with patch.object(FontRegistry, "load", return_value=registry), patch(
            "autobookforge.core.fonts.font_cache_dir", return_value=str(directory / "font-cache")
        ):
            built = pipeline.run(str(source), opts)
        self.assertTrue(built.success, built.message)
        self.assertTrue(built.epub_check["ok"], built.epub_check)
        report = built.report["typography"]["fonts"]
        self.assertIs(report.get("font_license_verified"), False, report)
        face, = report["faces"]
        self.assertTrue(face["ok"], face)
        self.assertEqual(face["role"], "note")
        variant, = face["variants"]
        self.assertEqual(variant["format"], "opentype")
        member = f"fonts/{variant['file']}"
        notice_member = f"fonts/OFL-{notice_pin}.txt"
        self.assertEqual(face["notice_evidence"], {
            "source_sha256": font_pin, "notice_sha256": notice_pin, "notice_member": notice_member,
        })
        book_path = Path(built.output_files["epub"])
        with ZipFile(book_path) as edition, ZipFile(illustrated_path) as control:
            self.assertIsNone(edition.testzip())
            opf = ET.fromstring(edition.read("EPUB/content.opf"))
            self.assertEqual(opf.findtext(".//{*}metadata/{*}title"), options["title"])
            self.assertEqual(opf.findtext(".//{*}metadata/{*}creator"), options["author"])
            self.assertIn(options["title"], ET.fromstring(edition.read("EPUB/titlepage.xhtml")).itertext())
            font_item, = [i for i in opf.findall(".//{*}manifest/{*}item") if i.get("href") == member]
            self.assertEqual(font_item.get("media-type"), "font/otf")
            self.assertEqual(edition.read(f"EPUB/{notice_member}"), notice)
            self.assertEqual(edition.namelist().count(f"EPUB/{notice_member}"), 1)
            subset = edition.read(f"EPUB/{member}")
            self.assertLess(len(subset), 1024**2)
            self.assertEqual(pin(subset), variant["sha256"])
            css = edition.read("EPUB/style/typography.css")
            self.assertTrue(f'url("../{member}") format("opentype")'.encode() in css)
            self.assertIn(b"--abf-font-note:", css)
            for xhtml in ("titlepage.xhtml", "chap_0000.xhtml", "chap_0001.xhtml",
                          "chap_0002.xhtml", FIGURE_INDEX_PATH):
                dom = ET.fromstring(edition.read("EPUB/" + xhtml))
                self.assertIn("style/typography.css", [node.get("href") for node in dom.findall(".//{*}link")])
            cover = Path(built.cover_path).read_bytes()
            self.assertTrue(cover.startswith(b"\x89PNG\r\n\x1a\n"))
            self.assertEqual(edition.read("EPUB/cover.png"), cover)
            leaf, = [i for i in opf.findall(".//{*}manifest/{*}item") if i.get("href") == FIGURE_INDEX_PATH]
            self.assertEqual(opf.findall(".//{*}spine/{*}itemref")[-1].get("idref"), leaf.get("id"))
            toc = ET.fromstring(edition.read("EPUB/nav.xhtml"))
            links = [(a.get("href"), a.text) for a in toc.findall(".//{*}a")]
            self.assertEqual([label for href, label in links if href in {
                f"chap_{i:04d}.xhtml" for i in range(3)}], titles)
            self.assertEqual(sum(href == FIGURE_INDEX_PATH for href, _ in links), 1)
            page = ET.fromstring(edition.read(f"EPUB/{FIGURE_INDEX_PATH}"))
            rows = page.findall(".//{*}ol/{*}li")
            self.assertEqual([row.findtext("{*}a") for row in rows], [item.caption for item in picks])
            for i, expected in enumerate(specs):
                name = f"chap_{i:04d}.xhtml"
                chapter = ET.fromstring(edition.read(f"EPUB/{name}"))
                old = ET.fromstring(control.read(f"EPUB/{name}"))
                body_path = ".//*[@class='chapter-body']/{*}p"
                self.assertEqual([x.text for x in chapter.findall(body_path)], [x.text for x in old.findall(body_path)])
                figure, = chapter.findall(".//{*}figure")
                image = figure.find("{*}img")
                self.assertEqual(image.get("alt"), expected.alt)
                self.assertEqual(figure.findtext("{*}figcaption"), expected.caption)
                self.assertEqual(edition.read(f"EPUB/{image.get('src')}"), expected.png)
                back = chapter.find(".//{*}a[@class='abf-figure-index-return']")
                if i == 1:
                    self.assertIsNone(back)
                else:
                    row = rows[i // 2]
                    self.assertEqual(row.find("{*}a").get("href"), f"{name}#{figure.get('id')}")
                    self.assertEqual(back.get("href"), f"{FIGURE_INDEX_PATH}#{row.get('id')}")
            with TTFont(BytesIO(subset)) as font_subset:
                cmap = font_subset.getBestCmap()
                body = "".join("".join(study) for study in STUDY)
                is_han = lambda ch: "\u4e00" <= ch <= "\u9fff"
                self.assertFalse({ch for ch in body if is_han(ch) and ord(ch) not in cmap})
                extras = FIGURE_INDEX_TITLE + FIGURE_INDEX_RETURN_LABEL + "".join(
                    item.alt + item.caption for item in specs)
                extra_han = {ch for ch in extras if is_han(ch) and ch not in body + options["title"] + options["author"]}
                self.assertGreaterEqual(len(extra_han), 10)
                self.assertFalse({ch for ch in extra_han if ord(ch) not in cmap})
                print(f"indexed serif EPUB {book_path.stat().st_size} B, subset {len(subset)} B, "
                      f"notice {len(notice)} B, cover {len(cover)} B, extra figure/index Han {len(extra_han)}")
        self.assertEqual(source.read_bytes(), baseline)
        self.assertEqual(pin(read_regular(font, 12 * 1024**2)), font_pin)
        self.assertEqual(pin(read_regular(ofl, 8 * 1024)), notice_pin)

    def _wenkai_subset(self, directory, intake, visible):
        from fontTools.ttLib import TTFont

        source = intake / "LXGWWenKaiLite-Regular.ttf"
        ofl = intake / "lxgw-wenkai-lite-v1.530-OFL.txt"
        source_pin = "f799a538a3355877e597a0ae04050e897932c9ae7689eb9227c2953c5dd549ea"
        ofl_pin = "0333a85fe077b6849f8e417acc44e8bd879442ceb681e271acf93e2d57fd4e2e"
        self.assertEqual(pin(read_regular(source, 16 * 1024**2)), source_pin)
        notice = read_regular(ofl, 8 * 1024)
        self.assertEqual(pin(notice), ofl_pin)
        font_id = "lxgw-wenkai-lite-regular"
        registry = FontRegistry(intake, {
            "discovery": {"roots": [str(intake)]},
            "fonts": [{"id": font_id, "file": source.name}],
            "roles": {"body": font_id},
            "notice_evidence": {"body": {
                "font_id": font_id, "source_sha256": source_pin,
                "notice_path": str(ofl), "notice_sha256": ofl_pin,
            }},
        })
        with patch("autobookforge.core.fonts.font_cache_dir", return_value=str(directory / "font-cache")):
            font_plan = registry.plan(visible, level="body", fmt="ttf", subset=True, tmp_dir=str(directory))
        (_, subset), = font_plan.files
        self.assertTrue(0 < len(subset) < 1024**2)
        subset_sha = pin(subset)
        report, = font_plan.report["faces"]
        variant, = report["variants"]
        self.assertEqual((variant["format"], variant["sha256"]), ("truetype", subset_sha))
        self.assertIs(font_plan.report["font_license_verified"], False)
        member = f"fonts/OFL-{ofl_pin}.txt"
        self.assertEqual(report["notice_evidence"], {
            "source_sha256": source_pin, "notice_sha256": ofl_pin, "notice_member": member,
        })
        self.assertEqual(dict(font_plan.licenses)[member].encode("utf8"), notice)
        with TTFont(BytesIO(subset)) as subset_font:
            self.assertFalse(set(map(ord, "".join(visible))).difference(subset_font.getBestCmap()))
        path = directory / "wenkai-print-subset.ttf"
        path.write_bytes(subset)
        return path, subset_sha, font_plan.report["faces"][0]["notice_evidence"], (
            (source, source_pin), (ofl, ofl_pin)
        )

    def _print_one_plate(self, directory, epub, chapter, registry):
        import pymupdf
        from prepare_epub_print_proof import _ART_HEADING, _NOTICE, print_proof

        font = Path(os.environ.get("WINDIR", r"C:\Windows")) / "Fonts" / "simhei.ttf"
        selection = json_file(directory, "print-selection.json", {
            "schema": "autobookforge.epub-public-excerpt-selection.v1",
            "chapters": [{"ordinal": chapter["ordinal"], "title": chapter["title"], "paragraphs": [STUDY[0][1]]}],
        })
        existing = json.loads(registry.read_bytes())["assets"]["fan"]
        plate_layout = "caption-above"
        proof_folder = registry.parent
        if os.environ.get("ABF_CLASSICAL_CENTERED_PLATE"):
            plate_layout = "centered"
            record = derive(json_file(directory, "fit-full-plate.json", {"schema": "autobookforge.asset-derivatives.v1",
                "assets": [{"source": PICKS[0][2], "source_sha256": PICKS[0][4], "operation": "fit",
                            "fit_box": [1450, 750], "output": "fan.png"}]}), "plate-assets")["assets"][0]
            self.assertNotIn("crop", record)
            proof_folder = directory / "plate-assets"
            (proof_folder / existing["evidence"]).write_bytes((registry.parent / existing["evidence"]).read_bytes())
            existing["png_sha256"] = record["derivative_sha256"]
        print_registry = json_file(proof_folder, "print-registry.json", {"schema": "autobookforge.local-assets.v1",
            "assets": {"fan": {**existing, "credit": "The Metropolitan Museum of Art, 1986.267.46, Public Domain; Gift of Robert Hatfield Ellsworth, 1986"}},
        })
        art = (print_registry, "fan", SCOPE, CAPTIONS[0])
        wenkai = os.environ.get("ABF_CLASSICAL_WENKAI_INTAKE")
        credit = json.loads(print_registry.read_bytes())["assets"]["fan"]["credit"]
        if wenkai:
            font, font_pin, font_evidence, font_sources = self._wenkai_subset(
                directory, Path(wenkai),
                (_NOTICE, chapter["title"], STUDY[0][1], _ART_HEADING, CAPTIONS[0], "Credit: " + credit,
                 "Page 0123456789"),
            )
        else:
            font_pin = pin(read_regular(font, 12 * 1024**2))
        inputs = (epub, selection, pin(epub.read_bytes()), font, font_pin, "148", "210", "14", "3", "4.3")
        plan = print_proof(*inputs, illustration=art, profile="editorial", plate_layout=plate_layout)
        output = directory / "local-art-proof.pdf"
        proof = print_proof(*inputs, illustration=art, profile="editorial", plate_layout=plate_layout,
                            output=output, accept=plan["accept"])
        self.assertFalse(proof["print_certified"])
        self.assertEqual(proof["font_sha256"], font_pin)
        self.assertEqual(proof["output_sha256"], pin(output.read_bytes()))
        with pymupdf.open(output) as pdf:
            page = pdf[proof["illustration"]["page"] - 1]
            self.assertEqual(len(page.get_image_info()), 1)
            self.assertAlmostEqual(page.trimbox.x1 - page.trimbox.x0, 419.52756, places=3)
            self.assertAlmostEqual(page.trimbox.y1 - page.trimbox.y0, 595.27559, places=3)
            if wenkai:
                for page_index, leaf in enumerate(pdf, 1):
                    lines = leaf.get_text("text", flags=pymupdf.TEXTFLAGS_TEXT | pymupdf.TEXT_INHIBIT_SPACES).splitlines()
                    self.assertEqual(lines[-1], f"Page {page_index}")
                    for word in leaf.get_text("words"):
                        self.assertGreaterEqual(word[0], leaf.trimbox.x0 + (14 * 72 / 25.4) - .25)
                        self.assertLessEqual(word[2], leaf.trimbox.x1 - (14 * 72 / 25.4) + .25)
                print(f"WenKai TTF subset {font.stat().st_size} B SHA {font_pin}; "
                      f"source {font_evidence['source_sha256']}; OFL {font_evidence['notice_sha256']}; "
                      f"PDF {proof['output_bytes']} B SHA {proof['output_sha256']}")
            if plate_layout == "centered":
                artwork, = page.get_image_info()
                self.assertEqual(artwork["width"], 1450)
                self.assertLess(artwork["bbox"][3], min(row[1] for row in page.get_text("words")))
            sample = page.get_pixmap(matrix=pymupdf.Matrix(.95, .95)).tobytes("jpeg", jpg_quality=84)
            self.assertLess(len(sample), 1024**2)
            print(f"editorial proof {len(pdf)} pages / raster {len(sample)} B / art box {proof['illustration']['box_pt']}")
            if os.environ.get("ABF_CLASSICAL_EMIT_PREVIEW"):
                print("INK_PREVIEW_" + b64encode(sample).decode("ascii"))
        if wenkai:
            for original_path, original_pin in font_sources:
                self.assertEqual(pin(read_regular(original_path, 16 * 1024**2)), original_pin)
