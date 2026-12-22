from dataclasses import replace
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from PIL import Image

from autobookforge.core.chapter_watermark import (
    WATERMARK_CLASS, WATERMARK_CSS, WATERMARK_PATH,
    load_chapter_watermark, prepare_chapter_watermark,
)
from autobookforge.core.splitter import BookSplit, Chapter


def graphic(size=(640, 280), *, animated=False):
    with BytesIO() as output:
        image = Image.new("RGB", size, (222, 222, 222))
        if animated:
            image.save(output, format="PNG", save_all=True, append_images=[Image.new("RGB", size, "black")])
        else:
            image.save(output, format="PNG")
        return output.getvalue()


class ChapterWatermarkTest(unittest.TestCase):
    def test_manifest_provides_only_local_pinned_png_and_escaped_credit(self):
        with TemporaryDirectory() as temp:
            root = Path(temp)
            image_file = root / "custom.png"
            manifest = root / "watermark.json"
            data = graphic()
            image_file.write_bytes(data)
            fields = dict(chapter_index=1, chapter_title="Chapter 2", png=image_file.name,
                          sha256=sha256(data).hexdigest(), credit="Credit <author> & workshop")

            def load(override=None):
                manifest.write_text(json.dumps(fields | (override or {})), encoding="utf8")
                return load_chapter_watermark(manifest)

            spec = load()
            self.assertEqual(spec.png, data)
            book = BookSplit("Sample", [Chapter(0, "Chapter 1", "Unchanged."), Chapter(1, "Chapter 2", "Body.")])
            self.assertEqual(prepare_chapter_watermark(book, spec), "Credit &lt;author&gt; &amp; workshop")
            self.assertNotIn(image_file.name, WATERMARK_CSS)
            self.assertIn('.' + WATERMARK_CLASS + '::before', WATERMARK_CSS)
            self.assertIn('url("../' + WATERMARK_PATH + '")', WATERMARK_CSS)
            self.assertIn("background-size: contain;", WATERMARK_CSS)
            self.assertIn("opacity: 0.32;", WATERMARK_CSS)
            self.assertIn("." + WATERMARK_CLASS + " + .chapter-body {", WATERMARK_CSS)
            with self.assertRaises(ValueError):
                load(dict(png="../custom.png"))
            with self.assertRaises(ValueError):
                load(dict(css="body{display:none}"))
            with self.assertRaises(ValueError):
                load(dict(credit="Bad\ncredit"))
            duplicate = BookSplit("Sample", [Chapter(0, "Chapter 2", "Earlier."), Chapter(1, "Chapter 2", "Later.")])
            for bad_book, bad_spec in ((duplicate, spec), (book, replace(spec, chapter_index=0)),
                                       (book, replace(spec, chapter_title="Changed"))):
                with self.subTest(book=bad_book, spec=bad_spec.chapter_title), self.assertRaises(ValueError):
                    prepare_chapter_watermark(bad_book, bad_spec)
            for changed in (graphic(animated=True), graphic((4097, 20)), data[:50]):
                with self.subTest(data_size=len(changed)), self.assertRaises(ValueError):
                    prepare_chapter_watermark(book, replace(spec, png=changed, sha256=sha256(changed).hexdigest()))
            image_file.write_bytes(data + b"!")
            with self.assertRaisesRegex(ValueError, "pinned PNG"):
                load()
