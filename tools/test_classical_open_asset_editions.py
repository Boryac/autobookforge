"""Opt-in witness using exact already acquired local assets; never bundles them."""

from base64 import b64encode
from hashlib import sha256
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api.artifact_spine import inspect_epub_spine
from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.chapter_watermark import load_chapter_watermark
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
            if os.environ.get("ABF_CLASSICAL_PRINT_PROOF"):
                self._print_one_plate(d, illustrated_path, selected[0], registry)
            for path, expected in sources:
                self.assertEqual(pin(read_regular(path, 4 * 1024**2)), expected)

    def _print_one_plate(self, directory, epub, chapter, registry):
        import pymupdf
        from prepare_epub_print_proof import print_proof

        font = Path(os.environ.get("WINDIR", r"C:\Windows")) / "Fonts" / "simhei.ttf"
        font_pin = pin(read_regular(font, 12 * 1024**2))
        selection = json_file(directory, "print-selection.json", {
            "schema": "autobookforge.epub-public-excerpt-selection.v1",
            "chapters": [{"ordinal": chapter["ordinal"], "title": chapter["title"], "paragraphs": [STUDY[0][1]]}],
        })
        inputs = (epub, selection, pin(epub.read_bytes()), font, font_pin, "148", "210", "14", "3", "4.3")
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
        plan = print_proof(*inputs, illustration=art, profile="editorial", plate_layout=plate_layout)
        output = directory / "local-art-proof.pdf"
        proof = print_proof(*inputs, illustration=art, profile="editorial", plate_layout=plate_layout,
                            output=output, accept=plan["accept"])
        self.assertFalse(proof["print_certified"])
        with pymupdf.open(output) as pdf:
            page = pdf[proof["illustration"]["page"] - 1]
            self.assertEqual(len(page.get_image_info()), 1)
            if plate_layout == "centered":
                artwork, = page.get_image_info()
                self.assertEqual(artwork["width"], 1450)
                self.assertLess(artwork["bbox"][3], min(row[1] for row in page.get_text("words")))
            sample = page.get_pixmap(matrix=pymupdf.Matrix(.95, .95)).tobytes("jpeg", jpg_quality=84)
            self.assertLess(len(sample), 1024**2)
            print(f"editorial proof {len(pdf)} pages / raster {len(sample)} B / art box {proof['illustration']['box_pt']}")
            if os.environ.get("ABF_CLASSICAL_EMIT_PREVIEW"):
                print("INK_PREVIEW_" + b64encode(sample).decode("ascii"))
