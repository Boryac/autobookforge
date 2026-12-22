import json
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from make_chapter_texture import render_texture
from check_epub_asset_inventory import inventory


class EpubInventoryTest(unittest.TestCase):
    def test_real_spine_cover_inline_and_css_watermark_evidence(self):
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.core.chapter_watermark import load_chapter_watermark
        from autobookforge.core.epub_builder import build_epub
        from autobookforge.core.splitter import BookSplit, Chapter

        with TemporaryDirectory() as scratch:
            d = Path(scratch)
            book = BookSplit("Example", [Chapter(0, "First", "First paragraph.", 1, None, None),
                                         Chapter(1, "Second", "Second paragraph.", 1, None, None)])
            registry, evidence, cover = (d / name for name in ("registry.json", "evidence.txt", "cover.png"))
            scope = "Private review"
            evidence.write_bytes(b"Separate human record")
            cover.write_bytes(render_texture("moon-gate"))
            entries = {}
            for key, preset in (("plate", "tidal-contour"), ("texture", "ink-edge")):
                png = d / (key + ".png")
                png.write_bytes(render_texture(preset))
                entries[key] = dict(png=png.name, png_sha256=sha256(png.read_bytes()).hexdigest(),
                                    evidence=evidence.name, evidence_sha256=sha256(evidence.read_bytes()).hexdigest(),
                                    source_label="Synthetic fixture", credit="Author test", human_use_scope=scope)
            def registry_entries(rows):
                registry.write_text(json.dumps({"schema": "autobookforge.local-assets.v1", "assets": rows}),
                                    encoding="utf8")
            registry_entries(entries)
            inline, watermark = (d / name for name in ("figure.json", "watermark.json"))
            for kind, pin, placement in (
                (inline, entries["plate"], dict(chapter_index=0, after_paragraph="First paragraph.",
                                                alt="Tidal pattern", caption="Author test")),
                (watermark, entries["texture"], dict(chapter_index=1, chapter_title="Second", credit="Author test")),
            ):
                kind.write_text(json.dumps(dict(png=pin["png"], sha256=pin["png_sha256"], **placement)), encoding="utf8")
            illustrated, decorated = (d / name for name in ("illustrated.epub", "decorated.epub"))
            build_epub(book, str(illustrated), cover_path=str(cover), inline_figure=load_inline_figure(inline))
            build_epub(book, str(decorated), chapter_watermark=load_chapter_watermark(watermark))
            cover_pin = sha256(cover.read_bytes()).hexdigest()

            def inspect(epub, **kwargs):
                return inventory(epub, registry, epub_sha256=sha256(epub.read_bytes()).hexdigest(),
                                 scope=kwargs.pop("scope", scope), **kwargs)

            ordinary = inspect(illustrated)
            self.assertEqual(ordinary["status"], "HOLD")
            self.assertEqual([item["finding"] for item in ordinary["images"] if item["status"] == "HOLD"],
                             ["unregistered-image"])
            separately = inspect(illustrated, cover_sha256=cover_pin)
            self.assertEqual(separately["status"], "CHECKED", separately)
            self.assertFalse(separately["publication_approved"])
            figure = next(row for row in separately["images"] if row["status"] == "CHECKED")
            self.assertIn("spine-xhtml", figure["references"])
            self.assertEqual(figure["asset_id"], "plate")
            self.assertEqual(figure["sha256"], entries["plate"]["png_sha256"])
            self.assertEqual(figure["evidence_sha256"], entries["plate"]["evidence_sha256"])
            background = inspect(decorated)
            self.assertEqual(background["status"], "CHECKED", background)
            self.assertIn("linked-css", background["images"][0]["references"])
            self.assertEqual(background["images"][0]["asset_id"], "texture")
            self.assertEqual(inspect(decorated, scope="Other")["images"][0]["finding"], "recorded-scope-mismatch")
            self.assertEqual(inspect(illustrated, cover_sha256="a"*64)["status"], "HOLD")
            reused = d / "reused.epub"
            with ZipFile(illustrated) as original, ZipFile(reused, "w") as altered:
                for member in original.namelist():
                    content = original.read(member)
                    if member == "EPUB/chap_0000.xhtml":
                        content = content.replace(b"images/figure-001.png", b"cover.png")
                    altered.writestr(member, content)
            replay = inspect(reused, cover_sha256=cover_pin)
            self.assertEqual(replay["status"], "HOLD")
            self.assertIn("separately-pinned-cover-missing-or-used-outside-cover-page", replay["findings"])
            with self.assertRaisesRegex(ValueError, "artifact SHA"):
                inventory(illustrated, registry, epub_sha256="b"*64, scope=scope)
            registry_entries({**entries, "ambiguous": entries["texture"]})
            self.assertEqual(inspect(decorated)["images"][0]["finding"], "ambiguous-registry-pin")
            registry_entries(entries)
            evidence.write_bytes(b"Changed outside the EPUB")
            invalid = inspect(decorated)
            self.assertEqual(invalid["images"][0]["registry_findings"], ["evidence-digest-mismatch"])
            self.assertEqual(invalid["status"], "HOLD")
