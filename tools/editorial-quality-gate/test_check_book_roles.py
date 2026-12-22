from pathlib import Path
import tempfile
import unittest
from zipfile import ZipFile

from check_book_roles import inspect, native_rear_role

NS = 'xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"'
ROLES = {"cover": "cover", "half": "halftitlepage", "title": "titlepage",
         "ch1": "chapter", "ch2": "chapter", "notes": "endnotes", "after": "afterword", "credit": "credits"}


def sample(target, *, malformed=False, front="metadata", hide="", toc=("ch1", "ch2"), strict_fixture=False):
    front_items = ["cover", "half", "title", "toc"] if front == "metadata" else ["toc"]
    order = front_items + ["ch1", "ch2", "notes", "after", "credit"]
    with ZipFile(target, "w") as z:
        z.writestr("mimetype", "application/epub+zip")
        z.writestr("META-INF/container.xml", '<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OPS/book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>')
        manifest = "".join('<item id="%s" href="%s.xhtml" media-type="application/xhtml+xml"%s/>'
                           % (k, k, ' properties="nav"' if k == "toc" else "") for k in order)
        manifest += '<item id="image" href="one.png" media-type="image/png"/>'
        spine = "".join(f'<itemref idref="{k}"/>' for k in order)
        z.writestr("OPS/book.opf", f'<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><manifest>{manifest}</manifest><spine>{spine}</spine></package>')
        for k in order:
            if k == "toc":
                links = "".join(f'<li><a href="{id}.xhtml#head">Item</a></li>' for id in toc)
                if strict_fixture and k == "ch2":
                    main += '<a id="second" role="doc-noteref" href="notes.xhtml#foot">1</a>'
                    main += '<a id="independent" role="doc-noteref" href="notes.xhtml#other">2</a>'
                if strict_fixture and k == "notes":
                    main = main.replace('<aside id="foot">', '<aside id="foot" epub:type="endnote">')
                    main = main.replace('</aside>', '<a href="ch2.xhtml#second" role="doc-backlink">Back</a></aside>')
                    main += '<aside id="other" role="doc-endnote">An unlinked note return is optional</aside>'
                body = f'<nav epub:type="toc" {hide}><ol>{links}</ol></nav>'
            else:
                role = ROLES[k] if k != "ch1" or front == "metadata" else ""
                main = '<h1 id="head">Synthetic text never in the report</h1>'
                if k == "ch1":
                    main += '<a id="from" epub:type="noteref" href="notes.xhtml#foot">1</a>'
                    main += ('<figure><img src="one.png"/><figcaption>Caption</figcaption></figure>' if malformed else
                             '<figure><img src="one.png" alt="Diagram"/><figcaption>Caption</figcaption></figure>')
                elif k == "notes":
                    ref = "missing" if malformed else "from"
                    main += f'<aside id="foot"><a href="ch1.xhtml#{ref}" epub:type="backlink">Back</a></aside>'
                if strict_fixture and k == "ch2":
                    main += '<a id="second" role="doc-noteref" href="notes.xhtml#foot">1</a>'
                    main += '<a id="independent" role="doc-noteref" href="notes.xhtml#other">2</a>'
                if strict_fixture and k == "notes":
                    main = main.replace('<aside id="foot">', '<aside id="foot" epub:type="endnote">')
                    main = main.replace('</aside>', '<a href="ch2.xhtml#second" role="doc-backlink">Back</a></aside>')
                    main += '<aside id="other" role="doc-endnote">An unlinked note return is optional</aside>'
                body = f'<section epub:type="{role}">{main}</section>'
            z.writestr(f"OPS/{k}.xhtml", f'<html {NS}><head><title>Fixture</title></head><body>{body}</body></html>')
        z.writestr("OPS/one.png", b"\x89PNG\r\n\x1a\n")


class TestQualityGate(unittest.TestCase):
    def run_fixture(self, **kwargs):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp, "book.epub")
            sample(path, **kwargs)
            return inspect(path, whole=True, require_endnotes=True, require_rear=True, require_credits=True)

    def test_present_roles_and_navigation_pass(self):
        result = self.run_fixture()
        self.assertTrue(result["ok"], result)
        self.assertEqual(result["counts"]["chapters"], 2)
        self.assertNotIn("Synthetic text", str(result))

    def test_role_from_markup_and_note_links(self):
        broken = self.run_fixture(front="plain", malformed=True)
        self.assertFalse(broken["ok"])
        for key in ("missing_cover", "missing_half_title", "missing_title", "unresolved_note_fragment", "image_alt_missing"):
            self.assertIn(key, broken["issues"])

    def test_unordered_and_hidden_toc(self):
        self.assertIn("toc_missing_or_reorders_chapters", self.run_fixture(toc=("ch2", "ch1"))["issues"])
        self.assertIn("exactly_one_visible_toc_required", self.run_fixture(hide='hidden="hidden"')["issues"])


    def test_only_visible_explicit_native_rights_and_colophon_slots_are_classified(self):
        from xml.etree import ElementTree as X

        def classify(member, semantics, *, hidden="", body_class="abf-whole-edition", structure="section"):
            markup = f'<body {NS} class="{body_class}"><{structure} class="abf-whole-rear" epub:type="{semantics}" {hidden}><h1>Title</h1><p>Statement</p></{structure}></body>'
            return native_rear_role("OEBPS/content.opf", "OEBPS/text/" + member,
                                    X.fromstring(markup), lambda node: "hidden" not in node.attrib)

        self.assertIsNone(classify("rights.xhtml", "backmatter"))
        self.assertEqual(classify("rights.xhtml", "backmatter copyright-page"), "rights")
        self.assertEqual(classify("edition.xhtml", "backmatter colophon"), "colophon")
        self.assertIsNone(classify("arbitrary.xhtml", "backmatter"))
        self.assertIsNone(classify("rights.xhtml", "backmatter manuscript"))
        self.assertIsNone(classify("rights.xhtml", "backmatter", body_class="custom"))
        self.assertIsNone(classify("rights.xhtml", "backmatter", hidden='hidden="hidden"'))
        self.assertIsNone(classify("rights.xhtml", "backmatter", structure="div"))
        self.assertIsNone(classify("rights.xhtml", "backmatter colophon"))

    def test_opt_in_matches_repeated_and_cross_document_note_edges(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp, "base.epub")
            sample(path, strict_fixture=True)
            report = inspect(path, strict_notes=True)
            self.assertTrue(report["ok"], report)

            for initial, replacement, key in [
                ('href="notes.xhtml#foot"', 'href="ch1.xhtml#head"', "semantic_noteref_target_not_note"),
                ('href="ch1.xhtml#from" epub:type="backlink"', 'href="ch2.xhtml#independent" epub:type="backlink"', "semantic_backlink_mismatch"),
            ]:
                altered = Path(tmp, key + ".epub")
                with ZipFile(path) as src, ZipFile(altered, "w") as out:
                    for member in src.namelist():
                        raw = src.read(member)
                        out.writestr(member, raw.replace(initial.encode(), replacement.encode(), 1))
                self.assertTrue(inspect(altered)["ok"])
                self.assertIn(key, inspect(altered, strict_notes=True)["issues"])


    def test_reject_unsafe_members(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp, "book.epub")
            sample(path)
            with ZipFile(path, "a") as z:
                z.writestr("../outside", "Do not access")
            self.assertIn("unsafe_or_duplicate_members", inspect(path, whole=True)["issues"])


if __name__ == "__main__":
    unittest.main()
