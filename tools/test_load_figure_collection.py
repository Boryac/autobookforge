import hashlib
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from PIL import Image
from autobookforge.core import chapter_figure as figure
from autobookforge.core.splitter import BookSplit, Chapter


class FigureCollectionLoaderTest(unittest.TestCase):
    def setUp(self):
        self.temp = TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.manifest = self.root / "figures.json"
        self.rows = []
        for index in range(2):
            name = f"plate{index}.png"
            with BytesIO() as stream:
                Image.new("RGB", (8, 8), (index, 2, 3)).save(stream, format="PNG")
                png = stream.getvalue()
            (self.root / name).write_bytes(png)
            self.rows.append(dict(chapter_index=index, png=name, sha256=hashlib.sha256(png).hexdigest(),
                                  alt=f"Alt {index}", caption=f"Caption {index}",
                                  placement="chapter_opener", chapter_title=f"Chapter {index}"))
        self.book = BookSplit("Fixture", [Chapter(i, f"Chapter {i}", f"Paragraph {i}.", 2) for i in range(2)])

    def load(self, *rows, schema="autobookforge.chapter-figures.v1"):
        self.manifest.write_text(json.dumps(dict(schema=schema, figures=rows)), encoding="utf8")
        return figure.load_inline_figure(self.manifest)

    def test_collection_path_and_markup_follow_chapter_order_legacy_unchanged(self):
        collection = self.load(*reversed(self.rows))
        self.assertTrue(figure.figures_are_openers(collection))
        prepared = figure.prepare_figures(self.book, collection)
        self.assertEqual([item[0].chapter_index for item in prepared], [0, 1])
        for number, (spec, path, uid, (placement, markup)) in enumerate(prepared, 1):
            self.assertEqual((path, uid, placement),
                             (f"images/figure-{number:03}.png", f"chapter_figure_{number:03}", None))
            self.assertIn(f'src="{path}"', markup)
            self.assertIn(f'alt="{spec.alt}"', markup)
        self.manifest.write_text(json.dumps(self.rows[0]), encoding="utf8")
        old = figure.load_inline_figure(self.manifest)
        self.assertIsInstance(old, figure.InlineFigureSpec)
        self.assertEqual(figure.prepare_figures(self.book, old)[0][1:3], ("images/figure-001.png", "chapter_figure"))

    def test_invalid_sets_duplicate_ids_and_limits(self):
        first, second = self.rows
        cases = [(), (first,), (first,) * 9, (first, {**second, "chapter_index": 0}),
                 (first, {**first, "chapter_index": 1}), (first, {**second, "sha256": "0" * 64})]
        for rows in cases:
            with self.subTest(rows=rows), self.assertRaises(ValueError):
                self.load(*rows)
        with self.assertRaises(ValueError):
            self.load(first, second, schema="unsupported")
        with patch.object(figure, "_MAX_COLLECTION_BYTES", (self.root / first["png"]).stat().st_size + 1):
            with self.assertRaises(ValueError):
                self.load(first, second)
        collection = self.load(first, second)
        with patch.object(figure, "_MAX_COLLECTION_PIXELS", 64 + 63), self.assertRaises(ValueError):
            figure.prepare_figures(self.book, collection)
        stale = self.load(first, {**second, "chapter_title": "Stale title"})
        with self.assertRaises(ValueError):
            figure.prepare_figures(self.book, stale)
