import json
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from PIL import Image
from _fox_story import FOX_CREDIT, FOX_SIZE
from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from make_chapter_texture import render_texture
from prepare_procedural_asset_pack import prepare as pack
from prepare_registered_figures import prepare_batch

SET=("fox-meadow-lantern","fox-lantern-creek")
ALTS=("An orange fox in a teal scarf takes a lantern under a tree in daylight.",
      "The same fox carries a glowing lantern across a creek bridge at dusk.")


def proof(root):
    scope="Synthetic two-scene picture-book illustration proof"
    req=root/"pack.json"
    req.write_text(json.dumps({"schema":"autobookforge.procedural-asset-pack.v1","scope":scope,
        "assets":[{"asset_id":preset,"preset":preset,"label":label} for preset,label in
                  zip(SET,("Day discovery","Dusk crossing"),strict=True)]}),encoding="utf8")
    pack(req,"pack")
    folder=root/"pack"
    titles=("Finding the lantern","Across the creek")
    placements=[dict(asset_id=asset,scope=scope,chapter=i,chapter_title=title,alt=alt,
                    caption=("Day: the fox finds the lantern." if i==0 else "Dusk: the fox crosses the creek."))
                for i,(asset,title,alt) in enumerate(zip(SET,titles,ALTS,strict=True))]
    spec=folder/"placements.json"
    spec.write_text(json.dumps({"schema":"autobookforge.registered-figure-placements.v1","placements":placements}),
                    encoding="utf8")
    prepare_batch(folder/"registry.json",spec,"illustrations.json")
    epub=root/"fox-and-the-lantern.epub"
    build_epub(BookSplit("Fox and the Lantern",[Chapter(0,titles[0],"The fox found a lantern."),
        Chapter(1,titles[1],"The fox lit it before crossing."),Chapter(2,"Home","Now the fox was home.")]),str(epub),
        inline_figure=load_inline_figure(folder/"illustrations.json"))
    return folder,epub


class FoxStoryTest(unittest.TestCase):
    def test_two_original_scenes_use_exact_distinct_assets_alt_and_shared_credit(self):
        with TemporaryDirectory() as tmp:
            folder,epub=proof(Path(tmp))
            pins=[]
            with ZipFile(epub) as archive:
                for i,preset in enumerate(SET):
                    p=folder/(preset+".png")
                    data=p.read_bytes()
                    self.assertEqual(render_texture(preset),data)
                    self.assertLess(len(data),140*1024)
                    pins.append(sha256(data).hexdigest())
                    with Image.open(p) as image:
                        self.assertEqual(image.size,FOX_SIZE)
                        colors = {color for _,color in image.getcolors(1024)}
                        self.assertIn((45,114,110),colors) # shared visible scarf
                        self.assertIn((217,118,65),colors) # shared character orange
                    member=f"EPUB/images/figure-{i+1:03}.png"
                    self.assertEqual(archive.read(member),data)
                    opening=archive.read(f"EPUB/chap_{i:04}.xhtml")
                    self.assertIn(ALTS[i].encode(),opening)
                    self.assertIn(FOX_CREDIT.encode(),opening)
                self.assertNotEqual(*pins)
                self.assertNotIn(b"<figure",archive.read("EPUB/chap_0002.xhtml"))
