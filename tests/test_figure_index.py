from dataclasses import replace
from hashlib import sha256
from io import BytesIO
import json
import unittest
from xml.etree import ElementTree as ET

from PIL import Image

from autobookforge.core.chapter_figure import InlineFigureCollection, InlineFigureSpec
from autobookforge.core.figure_index import (
    FIGURE_INDEX_PATH, FIGURE_INDEX_SCHEMA, parse_figure_index, prepare_figure_index,
)
from autobookforge.core.splitter import BookSplit, Chapter


def test_png(color):
    with BytesIO() as output, Image.new("RGB", (24, 16), color) as image:
        image.save(output, "PNG")
        return output.getvalue()


def make_fixture():
    chapters = [Chapter(i, f"第{i+1}章 <卷>", "带图正文。\n原文不要更改。") for i in range(4)]
    specs = []
    for i, color in enumerate(((38,70,81),(78,110,90),(118,90,66))):
        png = test_png(color)
        specs.append(InlineFigureSpec(i, None, png, sha256(png).hexdigest(),
            f"原图 {i+1} <替代文字>", f"图 {i+1} & 原始署名", chapter_title=chapters[i].title))
    return BookSplit("图录", chapters), tuple(specs)


def entry(spec):
    return dict(chapter_index=spec.chapter_index, png_sha256=spec.sha256, alt=spec.alt, caption=spec.caption)


def parse(entries):
    raw = json.dumps({"schema": FIGURE_INDEX_SCHEMA, "entries": entries}, ensure_ascii=False).encode()
    return parse_figure_index(raw)


class FigureIndexTest(unittest.TestCase):
    def test_prepared_native_figures_are_unchanged_and_subset_has_native_loi_links(self):
        book,specs = make_fixture()
        collection = InlineFigureCollection(specs)
        prepared = prepare_figure_index(book, collection, parse([entry(specs[0]),entry(specs[2])]))
        self.assertEqual([row[0] for row in prepared.figures], list(specs))
        self.assertEqual([ln.chapter_index for ln in prepared.links], [0,2])
        self.assertEqual(prepared.path, FIGURE_INDEX_PATH)
        nav = ET.fromstring(prepared.markup)
        self.assertEqual(nav.get("{http://www.idpf.org/2007/ops}type"), "loi")
        self.assertEqual(nav.findtext("h1"), "插图目录")
        rows = nav.findall("ol/li")
        self.assertEqual(len(rows), 2)
        for row,link,original in zip(rows,prepared.links,(specs[0],specs[2]),strict=True):
            self.assertEqual(row.get("id"), link.entry_id)
            self.assertEqual(row.findtext("p"), book.chapters[link.chapter_index].title)
            self.assertEqual(row.findtext("a"), original.caption)
            self.assertEqual(row.find("a").get("href"), f"chap_{link.chapter_index:04d}.xhtml#{link.figure_id}")
            back = ET.fromstring(link.return_markup)
            self.assertEqual(back.get("href"), f"{FIGURE_INDEX_PATH}#{row.get('id')}")
        self.assertIsNone(nav.find(".//img"))
        for spec, _, _, (_,markup) in prepared.figures:
            figure = ET.fromstring(markup)
            self.assertIsNone(figure.get("id"))
            self.assertEqual(figure.find("img").get("alt"), spec.alt)
            self.assertEqual(figure.findtext("figcaption"), spec.caption)

    def test_fail_closed_for_unselected_stale_order_duplicate_and_malformed(self):
        book,specs = make_fixture()
        first, second, third = map(entry,specs)
        collection = InlineFigureCollection(specs)
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            parse_figure_index(b'{"schema":"x","schema":"y","entries":[]}')
        for patch in ({"alt": "other"}, {"caption": "other"}, {"png_sha256": "0" * 64}, {"chapter_index": 3}):
            with self.subTest(patch=patch), self.assertRaisesRegex(ValueError,"selected figure"):
                prepare_figure_index(book, collection, parse([first | patch]))
        with self.assertRaisesRegex(ValueError, "distinct"):
            parse([first, first])
        with self.assertRaisesRegex(ValueError,"chapter order"):
            prepare_figure_index(book, collection, parse([third, first]))
        with self.assertRaisesRegex(ValueError,"exact chapter index"):
            prepare_figure_index(BookSplit(book.title,book.chapters+[book.chapters[0]]),
                                 collection, parse([first]))
        with self.assertRaisesRegex(ValueError,"pinned PNG"):
            prepare_figure_index(book, replace(specs[0],png=specs[1].png), parse([first]))
        with self.assertRaisesRegex(ValueError,"literal"):
            parse([first | {"after_paragraph":"must not be accepted"}])
        with self.assertRaisesRegex(ValueError,"field"):
            parse([second | {"chapter_index": True}])

    def test_mixed_figure_placement_is_not_reinterpreted_or_reordered(self):
        book,specs = make_fixture()
        after = replace(specs[2],chapter_title=None,after_paragraph="带图正文。")
        prepared = prepare_figure_index(book, InlineFigureCollection((after,specs[0])), parse([entry(after)]))
        self.assertEqual([row[0].chapter_index for row in prepared.figures],[0,2])
        self.assertEqual(prepared.figures[1][3][0],0)
        self.assertEqual(prepared.links[0].chapter_index,2)
        self.assertEqual(prepare_figure_index(book, after, parse([entry(after)])).links[0], prepared.links[0])
