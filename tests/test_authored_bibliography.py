import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile
from xml.etree import ElementTree as ET

from autobookforge.core.authored_bibliography import (
    parse_authored_bibliography,
    prepare_bibliography,
    validate_bibliography_source,
)
from autobookforge.core.epub_builder import build_epub, normalize_style, style_choices
from autobookforge.core.public_edition_history import EditionEntry, PublicEditionHistory
from autobookforge.core.scholarly_note import ScholarlyNote
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AuthoredBibliographyTest(unittest.TestCase):
    def test_real_epub_combines_disjoint_authored_note_and_bibliography(self):
        note_row = "An independent observation <exact>."
        citation_row = "Several limits & concerns [R]."
        label = "Author note"
        note_text = "Preserve author wording <exact> & complete."
        reference = "Author & editor. Record <exact>."
        note = ScholarlyNote(0, note_row, label, note_text)
        overlap = ScholarlyNote(0, citation_row, label, note_text)
        bibliography = parse_authored_bibliography(json.dumps({
            "schema": "autobookforge.authored-bibliography.v1", "entries": [
                {"marker": "[R]", "reference": reference,
                 "citations": [{"chapter_index": 0, "paragraph": citation_row}]},
            ],
        }).encode())
        raw = ("\u7b2c\u4e00\u7ae0 Field\r\n\r\n" + note_row + "\r\n\r\n" + citation_row).encode()
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "field.txt"
            source.write_bytes(raw)
            pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))

            def export(selected_note, folder):
                return pipeline.run(str(source), PipelineOptions(
                    output_dir=str(folder), cover=False, llm=False, correct_level=0,
                    font_embed="none", use_cache=False, style="referencefolio",
                    scholarly_note=selected_note, authored_bibliography=bibliography,
                ))

            out = root / "output"
            result = export(note, out)
            self.assertTrue(result.success, result.message)
            self.assertTrue(result.epub_check["ok"])
            path = Path(result.output_files["epub"])
            accepted = path.read_bytes()
            with ZipFile(path) as package:
                chapter = ET.fromstring(package.read("EPUB/chap_0000.xhtml"))
                bib = ET.fromstring(package.read("EPUB/abf-bibliography.xhtml"))
                nav = ET.fromstring(package.read("EPUB/nav.xhtml"))
            body = chapter.find(".//{*}div[@class='chapter-body']")
            footnote_link = body.find(".//*[@role='doc-noteref']")
            footnote = body.find("./*[@role='doc-footnote']")
            citation = body.find(".//*[@role='doc-biblioref']")
            note_paragraph = next(row for row in body if row.find(".//*[@role='doc-noteref']") is not None)
            citation_paragraph = next(row for row in body if row.find(".//*[@role='doc-biblioref']") is not None)
            self.assertEqual(note_paragraph.text, note_row + " ")
            self.assertEqual(footnote_link.text, label)
            self.assertEqual(footnote_link.get("href"), "#" + footnote.get("id"))
            self.assertEqual(footnote[0][0].text, label)
            self.assertEqual(footnote[0][0].tail, " " + note_text)
            self.assertEqual(footnote.find(".//{*}a").get("href"), "#" + footnote_link.get("id"))
            self.assertEqual("".join(citation_paragraph.itertext()), citation_row)
            self.assertLess(list(body).index(note_paragraph), list(body).index(citation_paragraph))
            self.assertIs(body[-1], footnote)
            href, fragment = citation.get("href").split("#")
            self.assertEqual(href, "abf-bibliography.xhtml")
            entry = bib.find(f".//*[@id='{fragment}']")
            self.assertEqual(entry.findtext("{*}p/{*}span[@class='abf-bibliography-text']"), reference)
            self.assertEqual(entry.find(".//{*}a").get("href"), "chap_0000.xhtml#" + citation.get("id"))
            self.assertEqual([link.get("href") for link in nav.findall(".//{*}a")][-2:],
                             ["chap_0000.xhtml", href])

            rejected = export(overlap, out)
            self.assertFalse(rejected.success)
            self.assertIn("same manuscript row", rejected.message)
            held = root / "held"
            self.assertFalse(export(overlap, held).success)
            self.assertFalse(held.exists())
            self.assertEqual(path.read_bytes(), accepted)
            direct = BookSplit("Research", [Chapter(0, "Field", note_row + "\n" + citation_row)])
            with self.assertRaisesRegex(ValueError, "same manuscript row"):
                build_epub(direct, str(path), style="referencefolio",
                           scholarly_note=overlap, authored_bibliography=bibliography)
            self.assertEqual(path.read_bytes(), accepted)
            self.assertEqual(source.read_bytes(), raw)

    def fixture(self):
        paragraphs = ["Visible prose <before> and [R1] after.",
                      "Different study [R2] at dusk.", "Unselected lookalike [R1].",
                      "Repeat citation [R1] elsewhere."]
        payload = {"schema": "autobookforge.authored-bibliography.v1", "entries": [
            {"marker": "[R1]", "reference": "Lee & Jin. Field Report (author supplied).", "citations": [
                {"chapter_index": 0, "paragraph": paragraphs[0]},
                {"chapter_index": 1, "paragraph": paragraphs[3]},
            ]},
            {"marker": "[R2]", "reference": "Recorded trace <serial A>.", "citations": [
                {"chapter_index": 0, "paragraph": paragraphs[1]},
            ]},
        ]}
        book = BookSplit("Research", [Chapter(0, "Field", "\n".join(paragraphs[:3])),
                                     Chapter(1, "Review", paragraphs[3])])
        return paragraphs, payload, book

    def test_exact_native_markup_and_matching_reverse_links(self):
        paragraphs, data, book = self.fixture()
        plan = parse_authored_bibliography(json.dumps(data).encode())
        blocks, page = prepare_bibliography(book, plan)
        self.assertEqual([set(rows) for rows in blocks.values()], [{0, 1}, {0}])
        docs = {0: [ET.fromstring(blocks[0][index]) for index in (0, 1)], 1: [ET.fromstring(blocks[1][0])]}
        bibliography = ET.fromstring(page)
        self.assertEqual(bibliography.get("role"), "doc-bibliography")
        targets = {li.get("id"): li for li in bibliography.findall("./ul/li")}
        self.assertEqual([li.findtext("p/span[@class='abf-bibliography-text']") for li in targets.values()], [
            row["reference"] for row in data["entries"]])
        for index, cited in docs.items():
            for row in cited:
                self.assertIn("".join(row.itertext()), paragraphs)
                anchor = row.find("a")
                self.assertEqual(anchor.get("role"), "doc-biblioref")
                target = targets[anchor.get("href").split("#")[1]]
                self.assertIn(f'chap_{index:04d}.xhtml#{anchor.get("id")}',
                              [back.get("href") for back in target.findall("./ul/li/a")])

    def test_ambiguous_markers_paragraphs_or_declarations_are_held(self):
        paragraphs, data, book = self.fixture()
        plan = parse_authored_bibliography(json.dumps(data).encode())
        validate_bibliography_source("\n".join(paragraphs), plan)
        with self.assertRaisesRegex(ValueError, "original manuscript"):
            validate_bibliography_source("\n".join(paragraphs[1:]), plan)
        original = book.chapters[0]
        for text in (original.content + "\n" + paragraphs[0], original.content.replace(paragraphs[0], "changed")):
            with self.assertRaises(ValueError):
                prepare_bibliography(BookSplit(book.title, [Chapter(0, original.title, text), book.chapters[1]]), plan)
        changed = paragraphs[0] + " [R1]"
        data["entries"][0]["citations"][0]["paragraph"] = changed
        chosen = parse_authored_bibliography(json.dumps(data).encode())
        altered = BookSplit(book.title, [Chapter(0, original.title, original.content.replace(paragraphs[0], changed)),
                                        book.chapters[1]])
        with self.assertRaisesRegex(ValueError, "marker must occur exactly once"):
            prepare_bibliography(altered, chosen)
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            parse_authored_bibliography(b'{"schema":"x","schema":"y"}')
        _, missing, original_book = self.fixture()
        missing["entries"][1]["citations"] = missing["entries"][0]["citations"][:1]
        with self.assertRaisesRegex(ValueError, "marker must occur exactly once"):
            prepare_bibliography(original_book, parse_authored_bibliography(json.dumps(missing).encode()))
        missing["entries"][0]["citations"].append(missing["entries"][0]["citations"][0])
        with self.assertRaisesRegex(ValueError, "Duplicate bibliography citation"):
            parse_authored_bibliography(json.dumps(missing).encode())
        with self.assertRaisesRegex(ValueError, "limit"):
            parse_authored_bibliography(b" " * (48 * 1024 + 1))

    def test_real_epub_citations_link_both_ways_and_history_stays_last(self):
        self.assertEqual(normalize_style("文献"), "referencefolio")
        self.assertIn({"id": "referencefolio", "label": "文献（候选）", "file": "referencefolio.css"}, style_choices())
        paragraphs, data, _ = self.fixture()
        plan = parse_authored_bibliography(json.dumps(data).encode())
        history = PublicEditionHistory(True, (
            EditionEntry("v1", "2024-01-01", ("Original public version.",)),
            EditionEntry("v2", "2024-05-01", ("Corrected author errata.",)),
        ))
        source_lines = ["第一章 河岸观察", *paragraphs[:3], "第二章 复核记录", paragraphs[3]]
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            manuscript = root / "field.txt"
            manuscript.write_text("\n\n".join(source_lines), encoding="utf8")
            pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))

            def export(out="out", **overrides):
                return pipeline.run(str(manuscript), PipelineOptions(
                    output_dir=str(root / out), cover=False, font_embed="none", use_cache=False, correct_level=0,
                    **({"authored_bibliography": plan, "public_edition_history": history} | overrides)
                ))

            result = export(style="文献")
            self.assertTrue(result.success, result.message)
            self.assertTrue(result.epub_check["ok"])
            path = Path(result.output_files["epub"])
            accepted = path.read_bytes()
            baseline = export("baseline", style="literary")
            self.assertTrue(baseline.success, baseline.message)
            with ZipFile(path) as selected, ZipFile(baseline.output_files["epub"]) as reference:
                self.assertEqual(selected.namelist(), reference.namelist())
                for name in selected.namelist():
                    if name.endswith(".xhtml"):
                        self.assertEqual(selected.read(name), reference.read(name))
                css = selected.read("EPUB/style/main.css")
                self.assertIn(b".chapter-body .abf-bibliography-ref", css)
                self.assertIn(b"@media screen and (min-width: 44em)", css)
                self.assertIn(b"grid-template-columns: minmax(0, 1fr) minmax(0, 3fr);", css)
                self.assertIn(b".abf-bibliography-text { grid-column: 2; }", css)
                self.assertIn(b"margin-inline-start: calc(25% + .75em);", css)
                self.assertNotIn(b".abf-bibliography-text { grid-column: 2; }", reference.read("EPUB/style/main.css"))
            plain = export("plain", authored_bibliography=None)
            self.assertTrue(plain.success, plain.message)
            with ZipFile(path) as z, ZipFile(plain.output_files["epub"]) as control:
                chapters = {
                    f"chap_{i:04d}.xhtml": ET.fromstring(z.read(f"EPUB/chap_{i:04d}.xhtml")) for i in (0, 1)
                }
                bib = ET.fromstring(z.read("EPUB/abf-bibliography.xhtml"))
                nav = ET.fromstring(z.read("EPUB/nav.xhtml"))
                opf = ET.fromstring(z.read("EPUB/content.opf"))
                toc = [a.get("href") for a in nav.findall(".//{*}a")]
                self.assertEqual(toc[-2:], ["abf-bibliography.xhtml", "abf-edition-history.xhtml"])
                self.assertNotIn("EPUB/abf-bibliography.xhtml", control.namelist())
                self.assertEqual(z.read("EPUB/abf-edition-history.xhtml"), control.read("EPUB/abf-edition-history.xhtml"))
                hrefs = {el.get("id"): el.get("href") for el in opf.findall(".//{*}manifest/{*}item")}
                spine_hrefs = [hrefs[el.get("idref")] for el in opf.findall(".//{*}spine/{*}itemref")]
                self.assertEqual(spine_hrefs[-2:], toc[-2:])
                forward_links = set()
                for chapter_name, doc in chapters.items():
                    old = ET.fromstring(control.read("EPUB/" + chapter_name))
                    current_text = doc.find(".//*[@class='chapter-body']")
                    old_text = old.find(".//*[@class='chapter-body']")
                    self.assertEqual("".join(current_text.itertext()), "".join(old_text.itertext()))
                    for a in doc.findall(".//*[@role='doc-biblioref']"):
                        fragment = a.get("href").split("#")[1]
                        entry = bib.find(f".//*[@id='{fragment}']")
                        self.assertIsNotNone(entry)
                        return_url = f'{chapter_name}#{a.get("id")}'
                        self.assertIn(return_url, [back.get("href") for back in entry.findall(".//{*}a")])
                        forward_links.add(return_url)
                self.assertEqual(len(forward_links), 3)
                self.assertEqual(forward_links, {a.get("href") for a in bib.findall(".//{*}a")})
            manuscript.write_text("\n\n".join(line for line in source_lines if line != paragraphs[1]), encoding="utf8")
            self.assertFalse(export().success)
            self.assertEqual(path.read_bytes(), accepted)
            self.assertFalse(export("held", vertical=True).success)
            self.assertFalse((root / "held").exists())

    def test_real_epub_groups_distinct_citations_in_one_explicit_paragraph(self):
        paragraph = "Study <quoted> [A] meets [B] & limits."
        unselected = "Unselected [A] plus [B]."

        def plan(second_marker):
            # Reverse declaration order: prose order must still be [A], then [B].
            entries = [
                {"marker": second_marker, "reference": "Second authored record & detail."},
                {"marker": "[A]", "reference": "First authored record <exact>."},
            ]
            for entry in entries:
                entry["citations"] = [{"chapter_index": 0, "paragraph": paragraph}]
            return parse_authored_bibliography(json.dumps({
                "schema": "autobookforge.authored-bibliography.v1", "entries": entries,
            }).encode())

        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "citations.txt"
            raw = ("\u7b2c\u4e00\u7ae0 Field\r\n\r\n" + paragraph + "\r\n\r\n" + unselected).encode()
            source.write_bytes(raw)
            pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))

            def export(selection):
                return pipeline.run(str(source), PipelineOptions(
                    output_dir=str(root / "output"), style="referencefolio", cover=False, llm=False,
                    correct_level=0, font_embed="none", use_cache=False, authored_bibliography=selection,
                ))

            result = export(plan("[B]"))
            self.assertTrue(result.success, result.message)
            self.assertTrue(result.epub_check["ok"])
            path = Path(result.output_files["epub"])
            accepted = path.read_bytes()
            with ZipFile(path) as package:
                chapter = ET.fromstring(package.read("EPUB/chap_0000.xhtml"))
                bibliography = ET.fromstring(package.read("EPUB/abf-bibliography.xhtml"))
            rows = chapter.find(".//{*}div[@class='chapter-body']").findall("{*}p")
            selected = next(row for row in rows if "".join(row.itertext()) == paragraph)
            anchors = selected.findall("{*}a")
            self.assertEqual([anchor.text for anchor in anchors], ["[A]", "[B]"])
            self.assertEqual([anchor.get("id") for anchor in anchors], ["abf-bib-ref-2-1", "abf-bib-ref-1-1"])
            self.assertEqual([anchor.get("role") for anchor in anchors], ["doc-biblioref"] * 2)
            lookalike = next(row for row in rows if "".join(row.itertext()) == unselected)
            self.assertIsNone(lookalike.find("{*}a"))
            for anchor, exact_reference in zip(anchors, (
                "First authored record <exact>.", "Second authored record & detail.",
            ), strict=True):
                page, fragment = anchor.get("href").split("#", 1)
                self.assertEqual(page, "abf-bibliography.xhtml")
                entry = bibliography.find(f".//*[@id='{fragment}']")
                self.assertEqual(entry.findtext("{*}p/{*}span[@class='abf-bibliography-text']"), exact_reference)
                self.assertEqual(
                    [link.get("href") for link in entry.findall("{*}ul/{*}li/{*}a")],
                    ["chap_0000.xhtml#" + anchor.get("id")],
                )

            # "A]" is individually unique but overlaps the full [A] marker: hold it.
            try:
                overlapping = plan("A]")
            except ValueError as error:
                self.assertIn("overlap", str(error).lower())
            else:
                rejected = export(overlapping)
                self.assertFalse(rejected.success)
                self.assertIn("overlap", rejected.message.lower())
            self.assertEqual(path.read_bytes(), accepted)
            self.assertEqual(source.read_bytes(), raw)
