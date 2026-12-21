"""Exact Field fixture regressions; no filesystem output or native binary."""
from pathlib import Path
import unittest
from copy import deepcopy
from io import BytesIO
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from tools.check_layout_structure import CHAPTERS, MEMBERS, XHTML, field_signature, read_sections


def add(parent, tag, role="", text="", **attrs):
    node = ET.SubElement(parent, XHTML + tag, attrs)
    if role:
        node.set("class", role)
    node.text = text
    return node


def field_fixture():
    source = Path(__file__).resolve().parents[1] / "examples/field-observation-cjk.md"
    lines = source.read_text(encoding="utf-8").splitlines()
    first, second = [ET.Element(XHTML + "section") for _ in range(2)]
    pair = add(first, "div", "field-pair")
    for i, source_line in enumerate((12, 16)):
        heading_id = f"record-{i}"
        article = add(pair, "article", "field-record", **{"aria-labelledby": heading_id})
        add(article, "h3", text=lines[source_line][4:], id=heading_id)
        paragraph = add(article, "p")
        *measures, observation = lines[source_line + 2].split("。", 2)
        for measure in measures:
            label, value = measure.split("：")
            row = add(paragraph, "span", "field-metric-row", label + "：")
            add(row, "strong", "field-value", value).tail = "。"
        add(paragraph, "span", "field-observation-row", observation)
    add(first, "div", "field-shared-note", lines[20])
    exercise = add(second, "aside", "field-exercise", **{"aria-labelledby": "exercise"})
    add(exercise, "h3", text=lines[32][4:], id="exercise")
    add(exercise, "p", text=lines[34])
    return first, second


class FieldStructureTests(unittest.TestCase):
    def test_exact_fixture_and_same_id_in_separate_chapters(self):
        sections = field_fixture()
        self.assertIn("following shared note", field_signature(sections))
        first, second = sections
        heading_id = first[0][0][0].get("id")
        second[0].set("aria-labelledby", heading_id)
        second[0][0].set("id", heading_id)
        self.assertIn("following shared note", field_signature(sections))

    def test_missing_or_duplicated_shared_note_refuses(self):
        for mode in ("missing", "same-tag", "wrong-tag", "nested", "unmarked"):
            with self.subTest(mode=mode):
                first, second = field_fixture()
                note = deepcopy(first[1])
                if mode == "missing":
                    first.remove(first[1])
                elif mode == "nested":
                    add(first, "div").append(note)
                else:
                    if mode == "wrong-tag":
                        note.tag = XHTML + "p"
                    if mode == "unmarked":
                        note.attrib.clear()
                    first.append(note)
                with self.assertRaisesRegex(ValueError, "field-shared-note|shared note"):
                    field_signature((first, second))

    def test_exercise_duplicated_in_wrong_chapter_refuses(self):
        first, second = field_fixture()
        first.append(deepcopy(second[0]))
        with self.assertRaisesRegex(ValueError, "field-exercise"):
            field_signature((first, second))

    def test_heading_id_collision_within_chapter_refuses(self):
        first, second = field_fixture()
        one, two = first[0]
        heading_id = one[0].get("id")
        two[0].set("id", heading_id)
        two.set("aria-labelledby", heading_id)
        with self.assertRaisesRegex(ValueError, "duplicate id"):
            field_signature((first, second))


class NavigationTests(unittest.TestCase):
    @staticmethod
    def archive(mode="valid"):
        raw = BytesIO()
        nav = (f'<html xmlns="{XHTML[1:-1]}" xmlns:epub="http://www.idpf.org/2007/ops">'
               '<body><nav epub:type="toc"><ol>'
               '<li><a href="text/chapter-000.xhtml">First</a><ol>'
               '<li><a href="text/chapter-000.xhtml#section">Section</a><ol>'
               '<li><a href="text/chapter-000.xhtml#detail">Detail</a></li></ol></li></ol></li>'
               '<li><a href="text/chapter-001.xhtml">Second</a></li>'
               '</ol></nav></body></html>')
        if mode == "wrong-fragment":
            nav = nav.replace('#detail', '#missing')
        elif mode == "wrong-label":
            nav = nav.replace('>Detail</a>', '>Wrong</a>')
        elif mode == "wrong-level":
            nav = nav.replace('</a><ol><li><a href="text/chapter-000.xhtml#detail">',
                              '</a></li><li><a href="text/chapter-000.xhtml#detail">', 1)
            nav = nav.replace('</li></ol></li></ol></li>', '</li></ol></li>', 1)
        first = '<h1>First</h1><h2 id="section">Section</h2><h3 id="detail">Detail</h3>'
        if mode == "duplicate-target":
            first += '<p id="detail">Other</p>'
        members = {name: b'placeholder' for name in MEMBERS}
        members.update({
            'mimetype': b'application/epub+zip',
            'META-INF/container.xml': '<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>',
            'OEBPS/content.opf': '<package xmlns="http://www.idpf.org/2007/opf"><manifest><item href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/></manifest></package>',
            'OEBPS/nav.xhtml': nav,
        })
        if mode == "not-declared":
            members['OEBPS/content.opf'] = members['OEBPS/content.opf'].replace('properties="nav"', '')
        for name, chapter in zip(CHAPTERS, (first, '<h1>Second</h1>')):
            members[name] = f'<html xmlns="{XHTML[1:-1]}"><body><section class="abf-chapter">{chapter}</section></body></html>'
        with ZipFile(raw, "w") as output:
            for name in ("mimetype", *sorted(MEMBERS - {"mimetype"})):
                output.writestr(name, members[name])

        class Archive:
            def open(self, _mode):
                return BytesIO(raw.getvalue())

        return Archive()

    def test_nested_toc_matches_exact_chapter_heading_targets(self):
        self.assertEqual(len(read_sections(self.archive())), 2)

    def test_broken_or_undeclared_toc_refuses(self):
        for mode in ('wrong-fragment', 'wrong-label', 'wrong-level', 'duplicate-target', 'not-declared'):
            with self.subTest(mode=mode), self.assertRaisesRegex(ValueError, 'TOC|navigation'):
                read_sections(self.archive(mode))


if __name__ == "__main__":
    unittest.main()
