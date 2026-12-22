from dataclasses import replace
import json
import unittest
from xml.etree import ElementTree as ET

from autobookforge.core.authored_castfolio import (
    CASTFOLIO_PATH, CASTFOLIO_SCHEMA, CASTFOLIO_VOCAB, locate_castfolio_source,
    parse_castfolio, prepare_castfolio,
)
from autobookforge.core.splitter import BookSplit, Chapter

EPUB = "http://www.idpf.org/2007/ops"
FIRST = "Act One"
ROSTER = "Author's roster"
GROUPS = (
    ("Night crew", (("Luo", "Recorder & night caller."), ("Fang", "Keeps the <old> keys."))),
    ("Visitors", (("Wei", "Arrives without an escort."),)),
)
LINES = (ROSTER, *(line for group, people in GROUPS for line in
                   (group, *(line for pair in people for line in pair))))
PROSE = "Unselected first-act prose. Fang: Do not move the lamp."
SOURCE = "\r\n".join((FIRST, "", *LINES, "", PROSE, "Act Two", "The final scene."))


def declaration():
    return {"schema": CASTFOLIO_SCHEMA, "first_chapter_title": FIRST, "heading": ROSTER,
            "groups": [{"heading": heading, "members": [{"name": name, "role": role}
                        for name, role in people]} for heading, people in GROUPS]}


def encode(data):
    return json.dumps(data, ensure_ascii=False).encode()


def book(rows=LINES, title=FIRST, starts=()):
    return BookSplit("Rehearsal", [
        Chapter(7, title, "\n".join((*starts, *rows, "", PROSE))),
        Chapter(12, "Act Two", "The final scene."),
    ])


class CastfolioTest(unittest.TestCase):
    def test_native_sections_and_order_without_inferred_relationships(self):
        selection = parse_castfolio(encode(declaration()))
        self.assertEqual(locate_castfolio_source(SOURCE, selection), tuple(range(2, 2+len(LINES))))
        source = book()
        p = prepare_castfolio(source, selection)
        self.assertEqual((p.path, p.source_chapter_index, p.consume_rows),
                         (CASTFOLIO_PATH, 7, tuple(range(len(LINES)))))
        self.assertEqual(p.epub_prefix, "z3998: " + CASTFOLIO_VOCAB)
        xml = ET.fromstring(p.markup)
        self.assertEqual(xml.get(f"{{{EPUB}}}type"), "frontmatter z3998:dramatis-personae")
        self.assertEqual(xml.attrib["aria-labelledby"], xml[0].attrib["id"])
        self.assertEqual(xml[0].text, ROSTER)
        self.assertEqual([x[0].text for x in xml[1:]], ["Night crew", "Visitors"])
        for group, (name, people) in zip(xml[1:], GROUPS, strict=True):
            self.assertEqual(group.get("aria-labelledby"), group[0].get("id"))
            self.assertEqual(group[1].tag, "ul")
            self.assertEqual(tuple((li[0].text, li[1].text) for li in group[1]), people)
        self.assertNotIn(PROSE, p.markup)
        self.assertNotIn("href=", p.markup)
        self.assertIn(PROSE, source.chapters[0].content)

    def test_refuses_ambiguous_late_moved_reordered_or_fenced_source(self):
        selection = parse_castfolio(encode(declaration()))
        for raw in (SOURCE+"\n"+ROSTER, SOURCE.replace("Night crew", "Other group"),
                    "~~~txt\n"+SOURCE+"\n~~~", "~~~txt\n"+SOURCE,
                    SOURCE.replace(FIRST+"\r\n",FIRST+"\r\nordinary intrusion\r\n")):
            with self.subTest(raw=raw[:25]), self.assertRaises(ValueError):
                locate_castfolio_source(raw, selection)
        for changed in (book(title="Other act"), book(starts=(PROSE,)), book(rows=tuple(reversed(LINES))),
                        BookSplit("Rehearsal", list(reversed(book().chapters)))):
            with self.assertRaises(ValueError):
                prepare_castfolio(changed, selection)
        bad = declaration()
        bad["groups"][1]["members"][0]["name"] = "Luo"
        with self.assertRaises(ValueError):
            parse_castfolio(encode(bad))
        with self.assertRaises(ValueError):
            parse_castfolio(b'{"schema":"a","schema":"b"}')
        with self.assertRaises(ValueError):
            prepare_castfolio(book(), replace(selection, heading="x\nInjected"))
