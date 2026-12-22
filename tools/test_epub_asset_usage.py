import json
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from check_epub_asset_inventory import _scan, inventory
from make_chapter_texture import write_texture


class AssetUsageTest(unittest.TestCase):
    def test_same_book_repeat_and_exact_static_usage_locations(self):
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.core.chapter_watermark import load_chapter_watermark
        from autobookforge.core.epub_builder import build_epub
        from autobookforge.core.splitter import BookSplit, Chapter

        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            image, evidence = d / "art.png", d / "source.txt"
            pin = write_texture("tidal-contour", image)
            other = d / "other.png"
            second_pin = write_texture("moon-gate", other)
            evidence.write_text("Synthetic review only.", encoding="utf8")
            def write(name, data):
                path = d / name
                path.write_text(json.dumps(data), encoding="utf8")
                return path
            registry = write("registry.json", {"schema": "autobookforge.local-assets.v1", "assets": {
                "art": dict(png=image.name, png_sha256=pin, evidence=evidence.name,
                            evidence_sha256=sha256(evidence.read_bytes()).hexdigest(), source_label="Synthetic",
                            credit="Exact author credit", human_use_scope="Fixture"),
            }})
            first, second = "First chapter", "Second chapter"
            selection = load_inline_figure(write("figure.json", {
                "schema": "autobookforge.chapter-figures.v1",
                "figures": [dict(chapter_index=0, chapter_title=first, placement="chapter_opener", png=image.name,
                                 sha256=pin, alt="Curved tidal lines", caption="First image"),
                            dict(chapter_index=1, after_paragraph="Another paragraph.", png=other.name,
                                 sha256=second_pin, alt="Moon gate", caption="Second image")],
            }))
            background = load_chapter_watermark(write("watermark.json", dict(
                chapter_index=1, chapter_title=second, png=image.name, sha256=pin, credit="Exact author credit")))
            book = BookSplit("Example", [
                Chapter(0, first, "Not for copying in the report.", 1, None, None),
                Chapter(1, second, "Another paragraph.", 1, None, None),
                Chapter(2, "Third chapter", "Unselected chapter.", 1, None, None)])
            original, artifact = d / "source.epub", d / "sample.epub"
            build_epub(book, str(original), inline_figure=selection)
            with ZipFile(original) as source, ZipFile(artifact, "w") as repeated:
                for member in source.namelist():
                    repeated.writestr(member, image.read_bytes() if member == "EPUB/images/figure-002.png"
                                      else source.read(member))
            snapshot = artifact.read_bytes()
            package = "{http://www.idpf.org/2007/opf}"
            with ZipFile(artifact) as archive:
                opf = ET.fromstring(archive.read("EPUB/content.opf"))
                ids = {item.get("id"): item.get("href") for item in opf.findall(f"{package}manifest/{package}item")}
                actual_spine = [ids[row.get("idref")] for row in opf.findall(f"{package}spine/{package}itemref")]
            pin_by_spine = [actual_spine.index(f"chap_{index:04d}.xhtml") + 1 for index in range(3)]
            result = inventory(artifact, registry, epub_sha256=sha256(snapshot).hexdigest(), scope="Fixture")
            self.assertEqual(result["status"], "CHECKED", result)
            self.assertEqual(len(result["images"]), 2)
            first_use, second_use = sorted(
                (use for row in result["images"] for use in row["uses"]), key=lambda use: use["spine_ordinal"])
            self.assertEqual((first_use["kind"], second_use["kind"]), ("chapter-opener", "inline"))
            self.assertEqual([first_use["spine_ordinal"], second_use["spine_ordinal"]], pin_by_spine[:2])
            self.assertEqual([first_use["chapter_index"], second_use["chapter_index"]], [0, 1])
            self.assertEqual(result["advisories"], [{"code": "reused-image-across-chapters", "sha256": pin,
                                                     "spine_ordinals": pin_by_spine[:2]}])
            self.assertNotIn(first, json.dumps(result))
            self.assertNotIn("Not for copying", json.dumps(result))
            self.assertTrue(all("uses" not in row for row, _ in _scan(snapshot, set())))
            decorated = d / "background.epub"
            build_epub(book, str(decorated), chapter_watermark=background)
            usage = inventory(decorated, registry, epub_sha256=sha256(decorated.read_bytes()).hexdigest(),
                              scope="Fixture")
            self.assertEqual(usage["status"], "CHECKED")
            self.assertEqual(usage["images"][0]["uses"], [{
                "spine_ordinal": pin_by_spine[1], "chapter_index": 1, "kind": "chapter-background", "count": 1,
            }])
            self.assertEqual(usage["advisories"], [])
            generic = d / "generic.epub"
            with ZipFile(decorated) as source, ZipFile(generic, "w") as modified:
                for member in source.namelist():
                    data = source.read(member)
                    if member == "EPUB/style/main.css":
                        data = data.replace(b".abf-chapter-watermark::before", b".other-rule::before")
                    modified.writestr(member, data)
            explicit = inventory(generic, registry, epub_sha256=sha256(generic.read_bytes()).hexdigest(),
                                 scope="Fixture")
            self.assertEqual(explicit["status"], "CHECKED")
            self.assertIn("linked-css", explicit["images"][0]["references"])
            self.assertEqual(explicit["images"][0]["uses"], [])
    def test_real_stacked_roles_require_native_header_and_generated_css(self):
        from autobookforge.core.authored_composition import load_authored_composition
        from autobookforge.core.chapter_figure import InlineFigureSpec
        from autobookforge.core.chapter_watermark import ChapterWatermarkSpec
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
        from test_check_editorial_design_candidate import mutate
        from test_vet_whole_book_design_selection import fixture, png

        with TemporaryDirectory() as folder:
            root = Path(folder)
            fixture(root)
            title = "第一章 夜谈"
            background, opener = png("red"), png("blue")
            result = AutoBookPipeline(cache_dir=str(root / "cache")).run(
                str(root / "book.txt"), PipelineOptions(
                    output_dir=str(root / "out"), style="minimal", page_ornament="none", font_embed="none",
                    cover=False, llm=False, correct_level=0, use_cache=False, stack_chapter_art=True,
                    authored_composition=load_authored_composition(root / "design.json"),
                    chapter_watermark=ChapterWatermarkSpec(0, title, background, sha256(background).hexdigest(), "Texture note."),
                    inline_figure=InlineFigureSpec(0, None, opener, sha256(opener).hexdigest(), "Map alt.", "Map caption.", title),
                ))
            self.assertTrue(result.success, result.message)
            raw = Path(result.output_files["epub"]).read_bytes()
            names = ("EPUB/images/chapter-watermark-001.png", "EPUB/images/figure-001.png")

            def scan(artifact):
                findings = set()
                records = {row["member"]: row for row, _ in _scan(artifact, findings, with_usage=True)}
                self.assertEqual(findings, set())
                self.assertEqual(set(records), set(names))
                return [records[name] for name in names]

            entries = {}
            for name, payload in (("texture", background), ("map", opener)):
                img = root / f"{name}.png"
                img.write_bytes(payload)
                note = root / f"{name}.txt"
                note.write_text(f"Local synthetic {name} evidence", encoding="utf-8")
                entries[name] = {
                    "png": img.name, "png_sha256": sha256(payload).hexdigest(), "evidence": note.name,
                    "evidence_sha256": sha256(note.read_bytes()).hexdigest(), "source_label": "Synthetic",
                    "credit": "Author-recorded fixture credit", "human_use_scope": "Fixture",
                }
            registry = root / "registry.json"
            registry.write_text(json.dumps({"schema": "autobookforge.local-assets.v1", "assets": entries}), encoding="utf-8")
            full = inventory(Path(result.output_files["epub"]), registry, epub_sha256=sha256(raw).hexdigest(), scope="Fixture")
            self.assertEqual(full["status"], "CHECKED", full)
            self.assertFalse(full["publication_approved"])
            background_row, opener_row = scan(raw)
            self.assertEqual(background_row["references"], ["linked-css", "opf-image"])
            self.assertEqual(opener_row["references"], ["opf-image", "spine-xhtml"])
            bg_use, = background_row["uses"]
            op_use, = opener_row["uses"]
            self.assertEqual([bg_use["kind"], op_use["kind"]], ["chapter-background", "chapter-opener"])
            self.assertEqual(bg_use["spine_ordinal"], op_use["spine_ordinal"])
            self.assertEqual((bg_use["chapter_index"], op_use["chapter_index"]), (0, 0))
            self.assertNotEqual(background_row["sha256"], opener_row["sha256"])
            self.assertNotIn(title, json.dumps(full, ensure_ascii=False))

            hidden = mutate(raw, "chap_0000.xhtml", lambda data: data.replace(
                b'<header class="abf-chapter-watermark">', b'<header class="abf-chapter-watermark" hidden="hidden">', 1))
            self.assertNotEqual(hidden, raw)
            bg_fallback, op_fallback = scan(hidden)
            self.assertEqual(bg_fallback["references"], ["linked-css", "opf-image"])
            self.assertEqual(bg_fallback["uses"], [])
            self.assertEqual([use["kind"] for use in op_fallback["uses"]], ["inline"])

            noncanonical_css = mutate(raw, "main.css", lambda css: css.replace(b"opacity: 0.32;", b"opacity: 0.33;", 1))
            self.assertNotEqual(noncanonical_css, raw)
            bg_fallback, still_opener = scan(noncanonical_css)
            self.assertEqual(bg_fallback["uses"], [])
            self.assertIn("linked-css", bg_fallback["references"])
            self.assertEqual([use["kind"] for use in still_opener["uses"]], ["chapter-opener"])
