from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from PIL import Image
from autobookforge.core.chapter_watermark import load_chapter_watermark
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from make_chapter_texture import render_texture
from prepare_procedural_asset_pack import prepare as pack
from prepare_registered_watermarks import prepare


def proof(root, preset="engraved-cloud"):
    def write(path, data):
        path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf8")
        return path

    scope = "Synthetic original chapter watermark proof"
    pack(write(root/"source.json", {"schema": "autobookforge.procedural-asset-pack.v1", "scope": scope,
        "assets": [{"asset_id": "cloud", "preset": preset, "label": "Original watermark fixture"},
                   {"asset_id": "linen", "preset": "linen-swatch", "label": "Quiet linen"}]}), "pack")
    folder = root/"pack"
    choose = write(folder/"placements.json", {"schema": "autobookforge.registered-watermarks.v1", "scope": scope,
                   "placements": [{"asset_id": "cloud", "chapter_index": 0, "chapter_title": "\u4e91\u5f00"},
                                  {"asset_id": "linen", "chapter_index": 1, "chapter_title": "\u5f52\u821f"}]})
    receipt = prepare(folder/"registry.json", choose.name, "watermarks.json")
    epub = root/"cloud.epub"
    build_epub(BookSplit("\u6cb3\u5cb8\u5c0f\u8bb0", [
        Chapter(0, "\u4e91\u5f00", "\u6668\u96fe\u4ece\u6cb3\u5cb8\u6563\u5f00\u3002"),
        Chapter(1, "\u5f52\u821f", "\u5c0f\u821f\u987a\u6c34\u56de\u6765\u3002"),
        Chapter(2, "\u73e0\u5e18", "\u4e00\u9875\u666e\u901a\u6b63\u6587\u3002")]), str(epub),
        chapter_watermark=load_chapter_watermark(folder/"watermarks.json"))
    return folder, epub, receipt


class EngravedCloudTest(unittest.TestCase):
    def test_deterministic_transparent_cloud_and_exact_actual_chapter_package(self):
        with TemporaryDirectory() as tmp:
            folder, epub, receipt = proof(Path(tmp))
            png = (folder/"cloud.png").read_bytes()
            self.assertEqual(png, render_texture("engraved-cloud"))
            self.assertLess(len(png), 40*1024)
            self.assertFalse(receipt["publication_approved"])
            self.assertEqual(receipt["chapters"][0]["png_sha256"], sha256(png).hexdigest())
            with Image.open(BytesIO(png)) as picture, picture.getchannel("A") as alpha:
                self.assertEqual(picture.size, (720, 360))
                x0, y0, x1, y1 = alpha.getbbox()
                self.assertGreater(x0, 275)
                self.assertLess(x1, 703)
                self.assertGreater(y0, 48)
                self.assertLess(y1, 290)
            with ZipFile(epub) as archive:
                self.assertEqual(archive.read("EPUB/images/chapter-watermark-001.png"), png)
                self.assertEqual(archive.read("EPUB/images/chapter-watermark-002.png"), (folder/"linen.png").read_bytes())
                self.assertIn(b"abf-chapter-watermark", archive.read("EPUB/chap_0000.xhtml"))
                self.assertNotIn(b"abf-chapter-watermark", archive.read("EPUB/chap_0002.xhtml"))


    def test_distinct_deco_fan_uses_same_registered_output_without_touching_control(self):
        with TemporaryDirectory() as tmp:
            folder, epub, _ = proof(Path(tmp), "deco-fan")
            png = (folder/"cloud.png").read_bytes()
            self.assertEqual(png, render_texture("deco-fan"))
            self.assertNotEqual(png, render_texture("engraved-cloud"))
            self.assertLess(len(png), 40*1024)
            with Image.open(BytesIO(png)) as picture, picture.getchannel("A") as alpha:
                self.assertEqual(picture.size, (720, 360))
                left, top, right, bottom = alpha.getbbox()
                self.assertGreater(left, 333)
                self.assertLess(right, 710)
                self.assertGreater(top, 80)
                self.assertLess(bottom, 310)
            with ZipFile(epub) as archive:
                self.assertEqual(archive.read("EPUB/images/chapter-watermark-001.png"), png)
                self.assertEqual(archive.read("EPUB/images/chapter-watermark-002.png"),
                                 (folder/"linen.png").read_bytes())
                self.assertNotIn(b"abf-chapter-watermark", archive.read("EPUB/chap_0002.xhtml"))


if __name__ == "__main__":
    unittest.main()
