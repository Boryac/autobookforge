import ast
from dataclasses import replace
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from PIL import Image

from autobookforge.core.authored_map_plate import MAP_PLATE_SCHEMA, load_map_plate
from autobookforge.core.chapter_figure import InlineFigureSpec
from autobookforge.core.epub_builder import build_epub, style_choices
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

ROOT = Path(__file__).resolve().parents[1]
ANCHOR = "Read the survey map here, before continuing along the river."
TITLE = "Field survey route key"
LEGEND = ("Old bridge & sluice, kept as surveyed.", "Warning: <unverified reach> beyond the stone gate.",
          "Return from the lower sluice along the opposite bank.")
TAIL = ("The ordinary text resumes after the key and explains the limits of the field survey. "
        "These observations were recorded during a single afternoon and should not be taken as travel advice.")
SECOND = ("The unselected chapter describes the field notebook and the original scales used for the diagram. "
          "It contains neither a map plate nor an ordered key, and is not modified by a selection in chapter one.")
HEADINGS = ("\u7b2c\u4e00\u7ae0 \u6cb3\u53e3\u8e0f\u67e5", "\u7b2c\u4e8c\u7ae0 \u7530\u91ce\u7b14\u8bb0")


class MapplateLayoutTest(unittest.TestCase):
    def test_registered_and_local_cli_wiring(self):
        cli = (ROOT / "src/autobookforge/cli.py").read_text(encoding="utf-8")
        convert = next(node for node in ast.parse(cli).body
                       if isinstance(node, ast.FunctionDef) and node.name == "convert")
        code = ast.unparse(convert)
        self.assertTrue("--authored-map-plate" in code)
        self.assertIn("load_map_plate(authored_map_plate)", code)
        self.assertRegex(code, r"authored_map_plate=[a-z_]+")
        self.assertIn("mapplate", {style["id"] for style in style_choices()})

    def test_direct_builder_uses_only_pinned_map_and_never_writes_stale_output(self):
        art = BytesIO()
        Image.new("RGB", (280, 160), (45, 93, 85)).save(art, format="PNG")
        png = art.getvalue()
        figure = InlineFigureSpec(0, ANCHOR, png, sha256(png).hexdigest(), "Map alt.", "Map credit.")
        content = "\n".join((ANCHOR, TITLE, *LEGEND, TAIL))
        book = BookSplit("Test", [Chapter(0, HEADINGS[0], content)])
        with TemporaryDirectory() as folder:
            d = Path(folder)
            manifest = d / "map.json"
            manifest.write_text(json.dumps({
                "schema": MAP_PLATE_SCHEMA, "chapter_index": 0, "png_sha256": figure.sha256,
                "alt": figure.alt, "caption": figure.caption, "after_paragraph": ANCHOR,
                "legend_title": TITLE, "legend_rows": list(LEGEND),
            }), encoding="utf-8")
            selection = load_map_plate(manifest)
            for bad in ({}, {"authored_map_plate": selection},
                        {"authored_map_plate": selection, "inline_figure": figure, "vertical": True},
                        {"authored_map_plate": replace(selection, legend_title="Changed."), "inline_figure": figure}):
                with self.subTest(bad=bad), self.assertRaises(ValueError):
                    build_epub(book, str(d/"rejected.epub"), style="mapplate", **bad)
                self.assertFalse((d/"rejected.epub").exists())
            file = d / "direct.epub"
            build_epub(book, str(file), style="mapplate", inline_figure=figure, authored_map_plate=selection)
            with ZipFile(file) as exported:
                shown = ET.fromstring(exported.read("EPUB/chap_0000.xhtml"))
                rail = shown.find(".//*[@class='abf-map-plate']")
                self.assertIsNotNone(rail)
                image = rail.find(".//{*}img")
                self.assertEqual(exported.read("EPUB/" + image.get("src")), png)
                self.assertEqual(image.get("alt"), figure.alt)
                self.assertEqual(rail.findtext(".//{*}figcaption"), figure.caption)
                self.assertEqual(tuple(node.text for node in rail.findall(".//{*}li")), LEGEND)

    def test_actual_native_pair_with_exact_pinned_map_and_legend(self):
        art = BytesIO()
        image = Image.new("RGB", (372, 264), (32, 94, 99))
        image.paste((227, 215, 179), (22, 30, 315, 92))
        image.save(art, format="PNG")
        png = art.getvalue()
        figure = InlineFigureSpec(0, ANCHOR, png, sha256(png).hexdigest(),
                                  "Schematic test map of an imagined reach.",
                                  "Survey plate & original synthetic asset.")
        raw = "\r\n".join((HEADINGS[0], "", ANCHOR, TITLE, *LEGEND, "", TAIL, "",
                           HEADINGS[1], "", SECOND)).encode()
        with TemporaryDirectory() as folder:
            d = Path(folder)
            source = d / "two-chapters.txt"
            source.write_bytes(raw)
            manifest = d / "map.json"
            manifest.write_text(json.dumps({
                "schema": MAP_PLATE_SCHEMA, "chapter_index": 0, "png_sha256": figure.sha256,
                "alt": figure.alt, "caption": figure.caption, "after_paragraph": ANCHOR,
                "legend_title": TITLE, "legend_rows": list(LEGEND),
            }), encoding="utf-8")
            selection = load_map_plate(manifest)
            opts = PipelineOptions(title="Waterway survey", author="Synthetic Author",
                                   correct_level=0, llm=False, cover=False, font_embed="none",
                                   inline_figure=figure, authored_map_plate=selection)
            paths = []
            for style in ("mapplate", "literary"):
                result = AutoBookPipeline().run(str(source), replace(opts, style=style, output_dir=str(d/style)))
                self.assertTrue(result.success, result.message)
                paths.append(result.output_files["epub"])
            with ZipFile(paths[0]) as candidate, ZipFile(paths[1]) as control:
                for member in ("EPUB/chap_0000.xhtml", "EPUB/chap_0001.xhtml", "EPUB/nav.xhtml",
                               "EPUB/images/figure-001.png"):
                    self.assertEqual(candidate.read(member), control.read(member))
                self.assertEqual(candidate.read("EPUB/images/figure-001.png"), png)
                css = candidate.read("EPUB/style/main.css")
                self.assertIn(b"minmax(0, 3fr) minmax(0, 2fr)", css)
                self.assertNotIn(b".abf-map-plate", control.read("EPUB/style/main.css"))
                rendered = ET.fromstring(candidate.read("EPUB/chap_0000.xhtml"))
                body = rendered.find(".//*[@class='chapter-body']")
                self.assertIsNotNone(body)
                semantic = body.find("./*[@class='abf-map-plate']")
                self.assertIsNotNone(semantic)
                self.assertEqual([node.tag.split("}")[-1] for node in semantic], ["figure", "section"])
                native, key = semantic
                self.assertEqual(native[0].get("alt"), figure.alt)
                self.assertEqual(native[1].text, figure.caption)
                self.assertEqual(key.get("aria-labelledby"), key[0].get("id"))
                self.assertEqual(key[0].text, TITLE)
                self.assertEqual(tuple(item.text for item in key[1]), LEGEND)
                words = [x.strip() for x in body.itertext() if x.strip()]
                self.assertEqual(words, [ANCHOR, figure.caption, TITLE, *LEGEND, TAIL])
                chapter2 = candidate.read("EPUB/chap_0001.xhtml").decode()
                self.assertIn(SECOND, chapter2)
                self.assertNotIn("abf-map-plate", chapter2)
            self.assertEqual(source.read_bytes(), raw)
            rejected = replace(opts, style="mapplate", output_dir=str(d/"reject"))
            for bad in (
                replace(rejected, authored_map_plate=None),
                replace(rejected, inline_figure=None),
                replace(rejected, llm=True),
                replace(rejected, correct_level=1),
                replace(rejected, page_ornament="segment"),
                replace(rejected, formats=["pdf"]),
                replace(rejected, vertical=True),
                replace(rejected, authored_map_plate=replace(selection, chapter_index=1)),
            ):
                with self.subTest(bad=bad):
                    self.assertFalse(AutoBookPipeline().run(str(source), bad).success)
                    self.assertFalse((d/"reject").exists())
            for changed in (raw.replace(LEGEND[1].encode(), b"Stale legend."), raw+b"\r\n"+ANCHOR.encode()):
                source.write_bytes(changed)
                self.assertFalse(AutoBookPipeline().run(str(source), rejected).success)
                self.assertFalse((d/"reject").exists())
            plain = BookSplit("No map", [Chapter(0, "No map", TAIL)])
            with self.assertRaises(ValueError):
                build_epub(plain, str(d/"builder-reject.epub"), style="mapplate")
            self.assertFalse((d/"builder-reject.epub").exists())
