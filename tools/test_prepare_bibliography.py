import json
import shutil
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from prepare_bibliography import prepare


@unittest.skipUnless(shutil.which("pandoc"), "requires local Pandoc")
class BibliographyConversionTest(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        root = Path(folder.name)
        self.library = root / "source.bib"
        self.template = root / "template.json"
        self.output = root / "result.json"
        self.row = {"marker": "[甲]", "reference": "@river",
                    "citations": [{"chapter_index": 0, "paragraph": "见记录[甲]。"}]}
        self.template.write_text(json.dumps({
            "schema": "autobookforge.authored-bibliography.v1", "entries": [self.row],
        }), encoding="utf-8")
        self.library.write_text("@book{river,title={河流},author={Ann Lee},year={2020}}", encoding="utf-8")

    def check_conversion(self):
        prepare(self.library, self.template, self.output)
        row = json.loads(self.output.read_bytes())["entries"][0]
        self.assertIn("河流", row["reference"])
        self.assertIn("Lee", row["reference"])
        self.assertEqual(row["marker"], self.row["marker"])
        self.assertEqual(row["citations"], self.row["citations"])

    def test_bibtex_and_no_overwrite(self):
        self.check_conversion()
        with self.assertRaises(FileExistsError):
            self.check_conversion()

    def test_csl_json(self):
        self.library = self.library.with_suffix(".json")
        self.library.write_text(json.dumps([{"id": "river", "type": "book", "title": "河流",
                                             "author": [{"family": "Lee"}]}]), encoding="utf-8")
        self.check_conversion()

    def test_unmatched_key(self):
        self.library.write_text("@book{other,title={Other}}", encoding="utf-8")
        with self.assertRaises(ValueError):
            prepare(self.library, self.template, self.output)
        self.assertFalse(self.output.exists())

    def test_duplicate_key_is_not_silently_merged(self):
        self.library.write_text("@book{river,title={One}} @book{river,title={Two}}", encoding="utf-8")
        with self.assertRaises(ValueError):
            prepare(self.library, self.template, self.output)
        self.assertFalse(self.output.exists())
