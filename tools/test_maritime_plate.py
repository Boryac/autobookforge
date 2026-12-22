from pathlib import Path
from tempfile import TemporaryDirectory
import json
import unittest
from zipfile import ZipFile

from PIL import Image
from _maritime_plate import MARITIME_CREDIT, MARITIME_SIZE
from make_chapter_texture import render_texture
from prepare_procedural_asset_pack import prepare as pack
from prepare_registered_figure import prepare
from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


def proof(root):
    scope = "Synthetic fiction, not a navigational image"
    alt = "A lone sail beside a pale, imagined coast with engraved waves."
    request = root/"asset-selection.json"
    request.write_text(json.dumps({"schema":"autobookforge.procedural-asset-pack.v1","scope":scope,
        "assets":[{"asset_id":"coast","preset":"maritime-contour-plate","label":"Fictional coast"},
                   {"asset_id":"river","preset":"river-mist-landscape","label":"Fictional river"}]}),encoding="utf8")
    pack(request,"pack")
    folder = root/"pack"
    prepare(folder/"registry.json","coast",scope,0,chapter_title="First sailing",alt=alt,
            caption="Invented shoreline; not a navigation chart.",output="figure.json")
    epub = root/"first-sailing.epub"
    build_epub(BookSplit("Tide notes",[Chapter(0,"First sailing","The boat did not leave before dawn."),
        Chapter(1,"Mooring","The canvas was dry.")]),str(epub),inline_figure=load_inline_figure(folder/"figure.json"))
    return folder,epub,alt


class MaritimePlateTest(unittest.TestCase):
    def test_real_registered_opener_no_map_claim_and_untouched_control(self):
        with TemporaryDirectory() as tmp:
            folder,epub,alt=proof(Path(tmp))
            source=(folder/"coast.png").read_bytes()
            self.assertEqual(source,render_texture("maritime-contour-plate"))
            self.assertNotEqual(source,(folder/"river.png").read_bytes())
            self.assertLess(len(source),160*1024)
            with Image.open(folder/"coast.png") as art:
                self.assertEqual(art.size,MARITIME_SIZE)
            with ZipFile(epub) as archive:
                self.assertEqual(archive.read("EPUB/images/figure-001.png"),source)
                opening=archive.read("EPUB/chap_0000.xhtml")
                self.assertIn(alt.encode(),opening)
                self.assertIn(MARITIME_CREDIT.encode(),opening)
                self.assertLess(opening.index(b"<figure"),opening.index(b"The boat"))
                self.assertNotIn(b"figure-001.png",archive.read("EPUB/chap_0001.xhtml"))
