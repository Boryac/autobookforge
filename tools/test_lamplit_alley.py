from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from PIL import Image
from _lamplit_alley import ALLEY_CREDIT, ALLEY_SIZE
from _arch_alley import ARCH_CREDIT
from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from make_chapter_texture import render_texture
from prepare_asset_contact_sheet import prepare as sheet
from prepare_procedural_asset_pack import prepare as pack
from prepare_registered_figure import prepare


def proof(root, preset="lamplit-alley", companion="stone-arch-engraving"):
    def write(path, data):
        path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf8")
        return path
    scope = "Synthetic chapter opener proof only"
    pack(write(root/"source.json", {"schema": "autobookforge.procedural-asset-pack.v1", "scope": scope,
        "assets": [{"asset_id": "alley", "preset": preset, "label": "Selected alley composition"},
                   {"asset_id": "arch", "preset": companion, "label": "Companion illustration"}]}), "pack")
    folder = root/"pack"
    registry = folder/"registry.json"
    entries = json.loads(registry.read_bytes())["assets"]
    sheet(registry, write(folder/"select.json", {"schema": "autobookforge.asset-contact-sheet-selection.v1",
          "scope": scope, "assets": [{"asset_id": k, "png_sha256": r["png_sha256"]} for k, r in entries.items()]}).name,
          "contact")
    alt = "Amber windows open onto a narrow, blue-black alley."
    if preset == "alley-through-arch":
        alt = "Beyond a stone arch, an unlit figure faces a narrow street and amber windows."
    title = "Lantern Street"
    prepare(registry, "alley", scope, 0, chapter_title=title, alt=alt, caption="Imagined night scene.", output="figure.json")
    epub = root/"lantern-street.epub"
    build_epub(BookSplit("City notebook", [Chapter(0, title, "The street was almost silent."),
               Chapter(1, "Crossing", "Only one light remained.")]), str(epub),
               inline_figure=load_inline_figure(folder/"figure.json"))
    return folder, epub, alt, entries["alley"]


class LamplitAlleyTest(unittest.TestCase):
    def test_real_registry_and_package_pin_original_art_credit_and_full_frame(self):
        with TemporaryDirectory() as tmp:
            folder, epub, alt, entry = proof(Path(tmp))
            png = (folder/"alley.png").read_bytes()
            self.assertEqual(png, render_texture("lamplit-alley"))
            self.assertLess(len(png), 160*1024)
            self.assertEqual(sha256(png).hexdigest(), entry["png_sha256"])
            self.assertEqual(entry["credit"], ALLEY_CREDIT)
            with Image.open(folder/"alley.png") as art:
                self.assertEqual(art.size, ALLEY_SIZE)
            receipt = json.loads((folder/"contact"/"receipt.json").read_bytes())
            self.assertEqual(receipt["assets"][0]["source_crop_xyxy_exclusive"], [0, 0, *ALLEY_SIZE])
            self.assertFalse(receipt["publication_approved"])
            with ZipFile(epub) as archive:
                self.assertEqual(archive.read("EPUB/images/figure-001.png"), png)
                first = archive.read("EPUB/chap_0000.xhtml")
                self.assertIn(alt.encode(), first)
                self.assertIn(ALLEY_CREDIT.encode(), first)
                self.assertLess(first.index(b"<figure"), first.index(b"The street was almost silent."))
                self.assertNotIn(b"figure-001.png", archive.read("EPUB/chap_0001.xhtml"))


    def test_arch_is_separate_pinned_composition_and_base_candidate_is_identical(self):
        with TemporaryDirectory() as tmp:
            folder, epub, alt, entry = proof(Path(tmp), "alley-through-arch", "lamplit-alley")
            image = (folder/"alley.png").read_bytes()
            base = (folder/"arch.png").read_bytes()
            self.assertEqual(image, render_texture("alley-through-arch"))
            self.assertNotEqual(base, image)
            self.assertEqual(sha256(base).hexdigest(), "6dd6721464a4252cc8014582b1a23cdd06385e6767c9869ee03724296ef01578")
            self.assertEqual(entry["credit"], ARCH_CREDIT)
            self.assertLess(len(image), 170*1024)
            with ZipFile(epub) as archive:
                self.assertEqual(archive.read("EPUB/images/figure-001.png"), image)
                opening = archive.read("EPUB/chap_0000.xhtml")
                self.assertIn(alt.encode(), opening)
                self.assertIn(ARCH_CREDIT.encode(), opening)
                self.assertNotIn(b"figure-001.png", archive.read("EPUB/chap_0001.xhtml"))


if __name__ == "__main__":
    unittest.main()
