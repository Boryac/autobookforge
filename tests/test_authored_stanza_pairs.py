import json
import unittest
from xml.etree import ElementTree as ET

from autobookforge.core.authored_stanza_pairs import (
    STANZA_PAIR_SCHEMA, locate_stanza_pairs, parse_stanza_pairs, prepare_stanza_pairs,
)
from autobookforge.core.splitter import BookSplit, Chapter

PAIRS = [
    {"heading": "At dusk", "source": {"label": "Original verse", "lang": "en", "dir": "ltr",
                                      "lines": ["A small bell rings.", "Water answers & falls."]},
     "translation": {"label": "\u0627\u0644\u062a\u0631\u062c\u0645\u0629", "lang": "ar", "dir": "rtl",
                     "lines": ["\u062c\u0631\u0633", "\u0645\u0627\u0621", "\u0635\u062f\u0649"]}},
    {"heading": "At dawn", "source": {"label": "Original verse", "lang": "en", "dir": "ltr",
                                      "lines": ["Sun leaves <a mark>.", "The steps are empty.", "A door opens."]},
     "translation": {"label": "\u0627\u0644\u062a\u0631\u062c\u0645\u0629", "lang": "ar", "dir": "rtl",
                     "lines": ["\u0634\u0645\u0633", "\u0639\u062a\u0628\u0629"]}},
]
ROWS = tuple(row for pair in PAIRS for row in
             (pair["heading"], pair["source"]["label"], *pair["source"]["lines"],
              pair["translation"]["label"], *pair["translation"]["lines"]))


def data():
    return {"schema": STANZA_PAIR_SCHEMA, "chapter_index": 7, "pairs": PAIRS}


def manifest(obj):
    return json.dumps(obj, ensure_ascii=False).encode()


class StanzaPairsTest(unittest.TestCase):
    def test_unequal_stanzas_preserve_different_direction_and_hard_lines(self):
        selection = parse_stanza_pairs(manifest(data()))
        source = "\r\n".join(("Prose before", *ROWS, "Prose after"))
        self.assertEqual(locate_stanza_pairs(source, selection), tuple(range(1, len(ROWS)+1)))
        book = BookSplit("Poem collection", [
            Chapter(7, "Paired evening poems", source), Chapter(9, "Ordinary work", "Unchanged"),
        ])
        blocks = prepare_stanza_pairs(book, selection)
        self.assertEqual(set(blocks), set(range(1, len(ROWS)+1)))
        self.assertTrue(all(not value for i, value in blocks.items() if i != 1))
        root = ET.fromstring(blocks[1])
        for pair, group in zip(PAIRS, root, strict=True):
            self.assertEqual(group[0].text, pair["heading"])
            self.assertEqual(group.get("aria-labelledby"), group[0].attrib["id"])
            for side, pane in zip(("source", "translation"), group[1], strict=True):
                original = pair[side]
                self.assertEqual(pane.attrib["lang"], original["lang"])
                self.assertEqual(pane.attrib["{http://www.w3.org/XML/1998/namespace}lang"], original["lang"])
                self.assertEqual(pane.attrib["dir"], original["dir"])
                self.assertEqual(pane[0].text, original["label"])
                self.assertEqual([child.text for child in pane[1] if child.tag=="span"], original["lines"])
                self.assertEqual(len(pane[1].findall("br")), len(original["lines"])-1)
        self.assertIn("&lt;a mark&gt;", blocks[1])
        self.assertNotIn("Prose after", blocks[1])
        self.assertIn("Prose after", book.chapters[0].content)

    def test_refuses_unknown_shape_false_spans_duplicates_bidi_and_code(self):
        spec = parse_stanza_pairs(manifest(data()))
        for source in ("\n".join((*ROWS, *ROWS)), "\n".join(reversed(ROWS)),
                       "~~~text\n"+"\n".join(ROWS)+"\n~~~", "~~~\n"+"\n".join(ROWS),
                       "\n".join((*ROWS[:3], "Injected prose", *ROWS[3:]))):
            with self.subTest(source=source[:25]), self.assertRaises(ValueError):
                locate_stanza_pairs(source, spec)
        for side in ({"dir": "auto"}, {"lang":"en\" onclick=\""}, {"lines":["", "short"]},
                     {"lines":["\u202econtrol"]}, {"label":"wrong\nleader"}, {"extra": "unverified"}):
            new = {**PAIRS[0], "translation": {**PAIRS[0]["translation"], **side}}
            payload = {**data(), "pairs": [new, PAIRS[1]]}
            with self.subTest(side=side), self.assertRaises(ValueError):
                parse_stanza_pairs(manifest(payload))
        with self.assertRaises(ValueError):
            parse_stanza_pairs(b'{"schema":"a","schema":"b"}')
        with self.assertRaises(ValueError):
            parse_stanza_pairs(manifest({**data(),"pairs":[PAIRS[0],PAIRS[0]]}))
        with self.assertRaises(ValueError):
            prepare_stanza_pairs(BookSplit("Book",[Chapter(3,"Wrong lead","\n".join(ROWS))]), spec)
