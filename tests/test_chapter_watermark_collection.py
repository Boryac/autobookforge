from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from PIL import Image

from autobookforge.core import chapter_watermark as water
from autobookforge.core.splitter import BookSplit, Chapter


class ChapterWatermarkCollectionTest(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)
        self.manifest = self.folder / "watermarks.json"
        self.rows = []
        for index in range(2):
            filename = f"figure-{index}.png"
            with BytesIO() as out:
                Image.new("RGB", (8, 8), (index * 27, 40, 50)).save(out, format="PNG")
                data = out.getvalue()
            (self.folder / filename).write_bytes(data)
            self.rows.append(dict(chapter_index=index, chapter_title=f"Title {index}", png=filename,
                                  sha256=sha256(data).hexdigest(), credit=f"Credit {index} & source"))
        self.book = BookSplit("Sample", [Chapter(i, f"Title {i}", "Manuscript paragraph.") for i in range(2)])

    def load(self, *rows, schema="autobookforge.chapter-watermarks.v1"):
        self.manifest.write_text(json.dumps(dict(schema=schema, watermarks=rows)), encoding="utf8")
        return water.load_chapter_watermark(self.manifest)

    def test_sorted_per_chapter_package_names_and_legacy_path(self):
        selected = self.load(*reversed(self.rows))
        self.assertIsInstance(selected, water.ChapterWatermarkCollection)
        prepared = water.prepare_chapter_watermarks(self.book, selected)
        self.assertEqual([entry[0].chapter_index for entry in prepared], [0, 1])
        css = water.watermark_styles(prepared)
        self.assertNotIn('  background-image: url("../' + water.WATERMARK_PATH + '");', css)
        for number, (spec, path, uid, css_class, credit) in enumerate(prepared, 1):
            self.assertEqual((path, uid, css_class),
                             (f"images/chapter-watermark-{number:03d}.png",
                              f"chapter_watermark_{number:03d}", f"abf-chapter-watermark-{number:03d}"))
            self.assertIn(f".abf-chapter-watermark.{css_class}::before", css)
            self.assertIn(f'url("../{path}")', css)
            self.assertEqual(credit, f"Credit {spec.chapter_index} &amp; source")
        self.assertEqual(prepared, water.prepare_chapter_watermarks(self.book, self.load(*self.rows)))
        self.manifest.write_text(json.dumps(self.rows[0]), encoding="utf8")
        legacy = water.load_chapter_watermark(self.manifest)
        self.assertIsInstance(legacy, water.ChapterWatermarkSpec)
        single = water.prepare_chapter_watermarks(self.book, legacy)
        self.assertEqual(single[0][1:4], (water.WATERMARK_PATH, "chapter_watermark", ""))
        self.assertEqual(water.watermark_styles(single), water.WATERMARK_CSS)

    def test_rejects_duplicate_selection_stale_second_and_capacity(self):
        a, b = self.rows
        for records in ((), (a,), (a,) * 5, (a, {**b, "chapter_index": 0}),
                        (a, {**b, "chapter_title": a["chapter_title"]}),
                        (a, {**b, "png": a["png"].upper()}), (a, {**b, "sha256": "0" * 64})):
            with self.subTest(records=records), self.assertRaises(ValueError):
                self.load(*records)
        with self.assertRaises(ValueError):
            self.load(a, b, schema="future-schema")
        image = self.folder / b["png"]
        saved = image.read_bytes()
        shared = (self.folder / a["png"]).read_bytes()
        image.write_bytes(shared)
        with self.assertRaisesRegex(ValueError, "distinct"):
            self.load(a, {**b, "sha256": a["sha256"]})
        image.write_bytes(saved)
        with patch.object(water, "_MAX_COLLECTION_BYTES", len(shared) + 1), self.assertRaises(ValueError):
            self.load(a, b)
        selected = self.load(a, b)
        with patch.object(water, "_MAX_COLLECTION_PIXELS", 127), self.assertRaises(ValueError):
            water.prepare_chapter_watermarks(self.book, selected)
        stale = self.load(a, {**b, "chapter_title": "Stale"})
        with self.assertRaisesRegex(ValueError, "stale"):
            water.prepare_chapter_watermarks(self.book, stale)
