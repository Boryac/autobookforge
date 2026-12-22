from io import BytesIO
import unittest
from zipfile import ZipFile
from xml.etree import ElementTree as ET
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import Image

from make_chapter_texture import PRESETS, PRESET_SIZES, render_texture, write_texture


def luminance(color):
    vals = [x / 255 for x in color]
    r, g, b = [x / 12.92 if x <= 0.04045 else ((x + .055) / 1.055) ** 2.4 for x in vals]
    return .2126 * r + .7152 * g + .0722 * b


class TextureTest(unittest.TestCase):
    def test_preset_geometry_is_distinct_and_palette_is_subdued(self):
        outputs = []
        for preset in PRESETS:
            with self.subTest(preset=preset):
                data = render_texture(preset)
                self.assertEqual(data, render_texture(preset))
                outputs.append(data)
                with Image.open(BytesIO(data), formats=("PNG",)) as image:
                    self.assertEqual(image.size, PRESET_SIZES[preset])
                    self.assertEqual(image.mode, "RGB")
                    self.assertFalse(image.is_animated)
                    if preset in ("botanical-engraving", "river-mist-landscape", "signal-geometry", "stone-arch-engraving"):
                        # Anti-aliased fine ink and midtones are purposeful; the old symbolic palette is unchanged.
                        self.assertGreater(len(image.getcolors(maxcolors=image.width * image.height)), 120)
                        continue
                    colors = image.getcolors(maxcolors=12)
                    self.assertGreaterEqual(len(colors), 3)
                    levels = [luminance(color) for _, color in colors]
                    ratio = (max(levels) + .05) / (min(levels) + .05)
                    self.assertGreater(ratio, 1.4)
                    self.assertLess(ratio, 1.8)
        self.assertEqual(len(set(outputs)), len(PRESETS))

    def test_unknown_preset_rejected(self):
        with self.assertRaises(ValueError):
            render_texture("unknown")

    def test_manifest_matches_bytes_and_does_not_overwrite_either_file(self):
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.core.epub_builder import build_epub
        from autobookforge.core.splitter import BookSplit, Chapter

        with TemporaryDirectory() as tmp:
            png = Path(tmp) / "chapter.png"
            manifest = png.with_suffix(".json")
            options = dict(chapter=0, anchor="First paragraph.", alt="Tidal lines", caption="Chapter texture.")
            manifest.write_text("untouched", encoding="utf-8")
            with self.assertRaises(FileExistsError):
                write_texture(PRESETS[0], png, **options)
            self.assertFalse(png.exists())
            self.assertEqual(manifest.read_text(), "untouched")
            png = Path(tmp) / "second.png"
            manifest = png.with_suffix(".json")
            digest = write_texture(PRESETS[0], png, **options)
            spec = load_inline_figure(manifest)
            self.assertEqual((spec.sha256, spec.png, spec.after_paragraph),
                             (digest, png.read_bytes(), options["anchor"]))
            with self.assertRaises(FileExistsError):
                write_texture(PRESETS[1], png, **options)
            self.assertEqual(load_inline_figure(manifest), spec)
            book = BookSplit("Sample", [Chapter(0, "Chapter", "First paragraph.\nSecond paragraph.", 2, None, None)])
            epub = Path(tmp) / "book.epub"
            build_epub(book, str(epub), inline_figure=spec)
            with ZipFile(epub) as archive:
                self.assertEqual(archive.read("EPUB/images/figure-001.png"), png.read_bytes())
                chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                figure = chapter.find(".//{*}figure[@class='abf-chapter-figure']")
                self.assertEqual(figure.find("{*}img").get("alt"), options["alt"])
                self.assertEqual(figure.find("{*}figcaption").text, options["caption"])
            with self.assertRaises(ValueError):
                write_texture(PRESETS[0], Path(tmp) / "invalid.png", chapter=0)
            self.assertFalse((Path(tmp) / "invalid.png").exists())

    def test_command_opener_packages_exact_guide_chapter_without_overwriting(self):
        import subprocess
        import sys

        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

        repo = Path(__file__).resolve().parents[1]
        chapter_guide = (repo / "docs/CHAPTER-OPENER-FIGURE.md").read_text(encoding="utf8")
        fence = chr(96) * 3
        contents = chapter_guide.split(fence + "text\n", 1)[1].split("\n" + fence, 1)[0]
        with TemporaryDirectory() as temp:
            root = Path(temp)
            source = root / "opening.txt"
            source.write_text(contents, encoding="utf8")
            png = root / "opener.png"
            title = contents.splitlines()[2]
            cmd = [sys.executable, "-B", str(repo / "tools/make_chapter_texture.py"), PRESETS[0],
                   str(png), "--chapter", "0", "--chapter-title", title,
                   "--alt", "Tidal lines", "--caption", "Chapter texture."]
            self.assertEqual(subprocess.run(cmd + ["--anchor", "First paragraph."],
                                            capture_output=True).returncode, 2)
            self.assertFalse(png.exists())
            subprocess.run(cmd, check=True, capture_output=True)
            manifest = png.with_suffix(".json")
            old = manifest.read_bytes()
            spec = load_inline_figure(manifest)
            self.assertEqual(spec.chapter_title, title)
            self.assertIsNone(spec.after_paragraph)
            self.assertEqual(subprocess.run(cmd, capture_output=True).returncode, 2)
            self.assertEqual(manifest.read_bytes(), old)
            self.assertEqual(png.read_bytes(), spec.png)
            result = AutoBookPipeline(cache_dir=str(root / "cache")).run(
                str(source), PipelineOptions(output_dir=str(root / "out"), correct_level=0, cover=False,
                                            use_cache=False, font_embed="none", inline_figure=spec))
            self.assertTrue(result.success, result.message)
            with ZipFile(result.output_files["epub"]) as archive:
                self.assertEqual(archive.read("EPUB/images/figure-001.png"), spec.png)
                chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                figure = chapter.find(".//{*}body/{*}div/{*}figure")
                self.assertIsNotNone(figure)
                self.assertEqual(figure.find("{*}img").get("alt"), spec.alt)

    def test_new_openers_share_palette_but_not_layout_or_canvas(self):
        with Image.open(BytesIO(render_texture("moon-gate"))) as gate, Image.open(
            BytesIO(render_texture("field-specimen"))
        ) as field:
            self.assertEqual({c for _, c in gate.getcolors()}, {c for _, c in field.getcolors()})
            self.assertEqual((gate.size, field.size), ((900, 360), (900, 480)))
            paper = gate.getpixel((0, 0))
            # The gate leaves the right third entirely open; the field plate carries its ticks there.
            self.assertEqual(gate.crop((570, 0, 900, 360)).getextrema(), tuple((v, v) for v in paper))
            self.assertNotEqual(field.crop((570, 0, 900, 480)).getextrema(), tuple((v, v) for v in paper))
