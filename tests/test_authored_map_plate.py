from dataclasses import replace
from hashlib import sha256
from io import BytesIO
import json
import unittest
from xml.etree import ElementTree as ET

from PIL import Image

from autobookforge.core.authored_map_plate import (
    MAP_PLATE_SCHEMA, locate_map_plate_rows, parse_map_plate, prepare_map_plate,
)
from autobookforge.core.chapter_figure import InlineFigureSpec, prepare_figures
from autobookforge.core.splitter import BookSplit, Chapter


class MapPlateTest(unittest.TestCase):
    def setUp(self):
        image = BytesIO()
        Image.new("RGB", (360, 240), (57, 82, 62)).save(image, format="PNG")
        self.image = image.getvalue()
        self.anchor = "This is the exact map introduction."
        self.title = "Author's route key"
        self.legend = ("Old bridge & sluice.", "Warning: <unverified reach>.")
        self.after = "Ordinary paragraph stays outside the plate."
        self.rows = (self.anchor, self.title, *self.legend, self.after)
        self.figure = InlineFigureSpec(4, self.anchor, self.image, sha256(self.image).hexdigest(),
                                       "Author map alt", "Map caption & exact credit")
        self.payload = {
            "schema": MAP_PLATE_SCHEMA, "chapter_index": 4, "png_sha256": self.figure.sha256,
            "alt": self.figure.alt, "caption": self.figure.caption, "after_paragraph": self.anchor,
            "legend_title": self.title, "legend_rows": list(self.legend),
        }
        self.spec = parse_map_plate(json.dumps(self.payload).encode())

    def book(self, rows):
        return BookSplit("Map draft", [
            Chapter(4, "First survey", "\n".join(rows)), Chapter(9, "Another route", "Not selected.")
        ])

    def test_exact_map_then_caption_then_ordered_legend(self):
        book = self.book(self.rows)
        expected = prepare_figures(book, self.figure)[0]
        p = prepare_map_plate(book, self.figure, self.spec)
        self.assertEqual(p.figure, expected)
        self.assertEqual(p.legend_rows, (1, 2, 3))
        self.assertEqual(locate_map_plate_rows("\r\n".join(self.rows), self.spec), (0, 1, 2, 3))
        xml = ET.fromstring(p.markup)
        self.assertEqual([node.tag for node in xml], ["figure", "section"])
        figure = xml[0]
        self.assertEqual(figure[0].get("alt"), self.figure.alt)
        self.assertEqual(figure[0].get("src"), expected[1])
        self.assertEqual(figure[1].text, self.figure.caption)
        self.assertEqual(xml[1][0].text, self.title)
        self.assertEqual([node.text for node in xml[1][1]], list(self.legend))
        self.assertNotIn(self.after, p.markup)
        fence = chr(96) * 3
        preceding_fence = (fence, "not a map", fence, *self.rows)
        self.assertEqual(prepare_map_plate(self.book(preceding_fence), self.figure, self.spec).legend_rows,
                         (4, 5, 6))


    def test_reordered_duplicate_fenced_stale_or_unpinned_are_rejected(self):
        sources = [
            (chr(96) * 3, *self.rows),
            (self.anchor, self.title, *reversed(self.legend)),
            (*self.rows, *self.rows),
            ("```", *self.rows, "```"),
            (self.anchor, "intervening source", self.title, *self.legend),
            (self.anchor, self.title, self.legend[0], " " + self.legend[1]),
        ]
        for rows in sources:
            with self.subTest(rows=rows), self.assertRaises(ValueError):
                prepare_map_plate(self.book(rows), self.figure, self.spec)
        for figure in (
            replace(self.figure, alt="Rewritten alt"),
            replace(self.figure, caption="Rewritten credit"),
            replace(self.figure, png=self.image+b"mutation"),
            replace(self.figure, after_paragraph=None, chapter_title="First survey"),
        ):
            with self.subTest(figure=figure), self.assertRaises(ValueError):
                prepare_map_plate(self.book(self.rows), figure, self.spec)
        with self.assertRaises(ValueError):
            parse_map_plate(b'{"schema":"a","schema":"b"}')
        for change in [dict(legend_rows=[self.legend[0]]), dict(legend_rows=[self.legend[0]]*2),
                       dict(chapter_index=True), dict(legend_title="Line\nBreak"), dict(source_url="https://example.com")]:
            with self.subTest(change=change), self.assertRaises(ValueError):
                parse_map_plate(json.dumps({**self.payload, **change}).encode())
