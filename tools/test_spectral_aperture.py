from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from PIL import Image
from _spectral_aperture import SPECTRAL_CREDIT, SPECTRAL_SIZE
from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from make_chapter_texture import render_texture
from prepare_procedural_asset_pack import prepare as pack
from prepare_registered_figure import prepare


def proof(root):
    scope = "Synthetic conceptual editorial plate"
    request=root/"request.json"
    request.write_text(json.dumps({"schema":"autobookforge.procedural-asset-pack.v1","scope":scope,
        "assets":[{"asset_id":"aperture","preset":"spectral-aperture-plate","label":"Concept aperture"},
                  {"asset_id":"signal","preset":"signal-geometry","label":"Signal plate"}]}),encoding="utf8")
    pack(request,"pack")
    folder=root/"pack"
    opener=folder/"figure.json"
    alt="Thin colored paths fan through overlapping rings on a dark field."
    caption="Concept artwork, not an optics simulation or measured data."
    receipt=prepare(folder/"registry.json","aperture",scope,0,chapter_title="Aperture",
                    alt=alt,caption=caption,output=opener.name)
    epub=root/"aperture-notebook.epub"
    build_epub(BookSplit("Aperture notebook",[Chapter(0,"Aperture","The chapter opens with an imagined visual."),
        Chapter(1,"Measurement","The comparison chapter contains no illustration.")]),
        str(epub),inline_figure=load_inline_figure(opener))
    return folder,epub,alt,caption,receipt


class SpectralApertureTest(unittest.TestCase):
    def test_actual_concept_illustration_pins_exact_bytes_credit_and_no_control_place(self):
        with TemporaryDirectory() as tmp:
            folder,epub,alt,caption,receipt=proof(Path(tmp))
            data=(folder/"aperture.png").read_bytes()
            self.assertEqual(data,render_texture("spectral-aperture-plate"))
            self.assertNotEqual(data,(folder/"signal.png").read_bytes())
            self.assertEqual(receipt["png_sha256"],sha256(data).hexdigest())
            self.assertLess(len(data),140*1024)
            with Image.open(folder/"aperture.png") as image:
                self.assertEqual(image.size,SPECTRAL_SIZE)
            with ZipFile(epub) as archive:
                self.assertEqual(archive.read("EPUB/images/figure-001.png"),data)
                opening=archive.read("EPUB/chap_0000.xhtml")
                self.assertIn(alt.encode(),opening)
                self.assertIn(caption.encode(),opening)
                self.assertIn(SPECTRAL_CREDIT.encode(),opening)
                self.assertLess(opening.index(b"<figure"),opening.index(b"The chapter opens"))
                self.assertNotIn(b"figure-001.png",archive.read("EPUB/chap_0001.xhtml"))
