"""Concerned with exact selection and preservation, not PDF conformance."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest

import pymupdf
from create_pdf_review import create_review


class PdfReview(unittest.TestCase):
    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        self.work = Path(self.scratch.name)
        self.input = self.work / "input.pdf"
        self.output = self.work / "out.pdf"
        self.manifest = self.work / "notes.json"

    def make(self, tagged=False, comment=False, form=False):
        with pymupdf.open() as d:
            page = d.new_page()
            page.insert_text((50, 50), "Unique review phrase. Repeat Repeat.")
            d.new_page().insert_text((50, 50), "Target")
            d[0].insert_link(dict(kind=pymupdf.LINK_GOTO, page=1, from_=pymupdf.Rect(50, 60, 100, 75),
                                  to=pymupdf.Point(50, 50)) | {"from": pymupdf.Rect(50, 60, 100, 75)})
            if tagged:
                d.xref_set_key(d.pdf_catalog(), "MarkInfo", "<< /Marked true >>")
            if comment:
                d[0].add_text_annot((120, 90), "existing discussion")
            if form:
                widget = pymupdf.Widget()
                widget.field_name = "Test"
                widget.field_type = pymupdf.PDF_WIDGET_TYPE_TEXT
                widget.rect = pymupdf.Rect(50, 100, 90, 120)
                d[0].add_widget(widget)
            d.save(self.input)
        return hashlib.sha256(self.input.read_bytes()).hexdigest()

    def notes(self, exact="Unique review phrase", comment="Keep the wording literal.", second=None):
        annotations = [dict(id="R1", page=1, exact_text=exact, comment=comment)]
        if second:
            annotations.append(dict(id="R2", page=1, exact_text=second, comment="Second."))
        self.manifest.write_text(json.dumps(dict(schema_version=1, annotations=annotations)), encoding="utf-8")

    def test_exact_highlight_comment_link_and_create_only(self):
        sha = self.make()
        self.notes(comment="LITERAL # <tag> \u4fdd\u7559")
        result = create_review(self.input, sha, self.manifest, self.output)
        self.assertEqual(result["annotations"], [{"id":"R1","page":1}])
        with pymupdf.open(self.input) as source, pymupdf.open(self.output) as review:
            self.assertEqual(source[0].get_text("words"), review[0].get_text("words"))
            self.assertEqual(source[0].get_links(), review[0].get_links())
            page = review[0]
            mark = next(page.annots())
            self.assertEqual(mark.info["content"], "LITERAL # <tag> \u4fdd\u7559")
            self.assertTrue(mark.rect.contains(source[0].search_for("Unique review phrase")[0]))
        after = self.output.read_bytes()
        with self.assertRaises(ValueError):
            create_review(self.input, sha, self.manifest, self.output)
        self.assertEqual(self.output.read_bytes(), after)
        self.assertEqual(hashlib.sha256(self.input.read_bytes()).hexdigest(), sha)

    def test_ambiguous_missing_overlap_wrong_hash_holds(self):
        sha = self.make()
        for exact, second, digest in [("Repeat",None,sha), ("repeat",None,sha),
                                      ("Unique review phrase","review phrase.",sha),
                                      ("Unique review phrase",None,"0"*64)]:
            self.notes(exact=exact, second=second)
            with self.assertRaises(ValueError):
                create_review(self.input, digest, self.manifest, self.output)
            self.assertFalse(self.output.exists())

    def test_existing_comments_or_tagging_held(self):
        self.notes()
        for opts in [dict(tagged=True),dict(comment=True),dict(form=True)]:
            sha = self.make(**opts)
            with self.assertRaises(ValueError):
                create_review(self.input, sha, self.manifest, self.output)
            self.assertFalse(self.output.exists())


if __name__ == "__main__":
    unittest.main()
