from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from _violet_bloom import BLOOM_CREDIT, BLOOM_SIZE
from PIL import Image
from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from make_chapter_texture import render_texture
from prepare_procedural_asset_pack import prepare as pack
from prepare_registered_figure import prepare


def proof(root):
    scope = "Synthetic fictional botanical chapter plate"
    alt = "A purple bloom, a smaller bud and long tapering leaves on warm paper."
    title = "Garden notebook"
    spec = root/"source.json"
    spec.write_text(json.dumps({"schema": "autobookforge.procedural-asset-pack.v1", "scope": scope,
        "assets": [{"asset_id": "color-plate", "preset": "violet-bloom-study", "label": "Fictional violet bloom"},
                   {"asset_id": "line-plate", "preset": "botanical-engraving", "label": "Monochrome specimen"}]}), encoding="utf8")
    pack(spec, "pack")
    folder = root/"pack"
    registry = folder/"registry.json"
    receipt = prepare(registry, "color-plate", scope, 0, chapter_title=title, alt=alt,
                      caption="Original invented floral study; no species identification.", output="figure.json")
    epub = root/"garden-notebook.epub"
    build_epub(BookSplit("Close observations", [Chapter(0, title, "In the garden, the rain had stopped."),
        Chapter(1, "Afterward", "The table was empty.")]), str(epub), inline_figure=load_inline_figure(folder/"figure.json"))
    return folder, epub, alt, receipt


class BloomStudyTest(unittest.TestCase):
    def test_exact_color_candidate_is_a_full_frame_registered_epub_opener(self):
        with TemporaryDirectory() as tmp:
            folder, epub, alt, receipt = proof(Path(tmp))
            art = folder/"color-plate.png"
            data = art.read_bytes()
            self.assertEqual(data, render_texture("violet-bloom-study"))
            self.assertNotEqual(data, (folder/"line-plate.png").read_bytes())
            self.assertEqual(receipt["png_sha256"], sha256(data).hexdigest())
            self.assertLess(len(data), 140*1024)
            with Image.open(art) as image:
                self.assertEqual(image.size, BLOOM_SIZE)
            with ZipFile(epub) as archive:
                self.assertEqual(archive.read("EPUB/images/figure-001.png"), data)
                first = archive.read("EPUB/chap_0000.xhtml")
                self.assertIn(alt.encode(), first)
                self.assertIn(BLOOM_CREDIT.encode(), first)
                self.assertLess(first.index(b"<figure"), first.index(b"In the garden"))
                self.assertNotIn(b"figure-001.png", archive.read("EPUB/chap_0001.xhtml"))
