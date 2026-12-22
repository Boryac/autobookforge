"""Strict reverse bridge from the generated native scaffold to a new Studio draft."""
import json
from pathlib import Path
import tempfile
import unittest

from bookfile_to_studio_draft import DraftError, prepare_portable, write_portable
from studio_draft_to_bookfile import create_scaffold, prepare
from test_studio_draft_to_bookfile import draft, heading, paragraph, payload


class NativeToStudioTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)

    def make(self, chapters):
        source = self.root / "starting.json"
        original = draft(chapters)
        source.write_bytes(payload(original))
        target = self.root / "native"
        create_scaffold(source, target)
        return original, target / "Bookfile.toml", target / "manuscript.txt"

    def test_roundtrip_preserves_metadata_source_roles_and_vertical_settings(self):
        old, bookfile, source = self.make([
            ("First", [heading("First"), paragraph("First 🦉 prose.")]),
            ("Second", [heading("Second"), paragraph("Second  prose.")]),
        ])
        old_project = bookfile.read_bytes()
        old_body = source.read_bytes()
        target = self.root / "recovered.json"
        self.assertEqual(write_portable(bookfile, target), (2, 4))
        result = json.loads(target.read_bytes())
        new = result["ast"]
        self.assertEqual(new["title"], old["ast"]["title"])
        self.assertEqual(new["author"], old["ast"]["author"])
        self.assertEqual(new["language"], old["ast"]["language"])
        self.assertEqual(new["chapters"][1]["blocks"], old["ast"]["chapters"][1]["blocks"])
        self.assertEqual([ch["id"] for ch in new["chapters"]], ["ch000", "ch001"])
        self.assertTrue(result["options"]["vertical"])
        self.assertEqual(result["options"]["base_font_size"], 17)
        self.assertNotIn("allow_noncommercial", result["options"])
        again = prepare(target.read_bytes())
        self.assertEqual(again.bookfile.encode(), old_project)
        self.assertEqual(again.body, old_body.decode("utf-8-sig"))
        with self.assertRaises(FileExistsError):
            write_portable(bookfile, target)
        self.assertEqual(bookfile.read_bytes(), old_project)
        self.assertEqual(source.read_bytes(), old_body)

    def test_markdown_plain_chapter_keeps_explicit_title_and_refuses_markup(self):
        _, bookfile, source = self.make([("One", [paragraph("Plain text"), paragraph("Another paragraph")])])
        content = bookfile.read_text(encoding="utf-8")
        bookfile.write_text(content.replace("manuscript.txt", "manuscript.md"), encoding="utf-8")
        markdown = source.with_suffix(".md")
        markdown.write_bytes(b"Plain text\r\n\r\nAnother paragraph\r\n")
        result, chapters, count = prepare_portable(bookfile)
        actual = json.loads(result)
        self.assertEqual((chapters, count), (1, 2))
        self.assertEqual(actual["ast"]["source_kind"], "markdown")
        self.assertEqual(actual["ast"]["chapters"][0]["title"], "One")
        for text in (b"> Quote\n", b"Plain **emphasis**\n", b"---\n", b"Unfinished\nline\n"):
            markdown.write_bytes(text)
            with self.subTest(text=text), self.assertRaises(DraftError):
                prepare_portable(bookfile)

    def test_refuses_hidden_rights_paths_and_native_sections_before_writes(self):
        _, bookfile, source = self.make([("One", [paragraph("Body")])])
        initial = bookfile.read_text(encoding="utf-8")
        out = self.root / "never.json"
        for invalid in (
            initial.replace("allow_noncommercial = false", "allow_noncommercial = true"),
            initial.replace("manuscript.txt", "../manuscript.txt"),
            initial + "\n[proofread]\nlevels = [\"L3\"]\n",
            initial + "\n[[chapters]]\nsource = \"manuscript.md\"\n",
        ):
            bookfile.write_text(invalid, encoding="utf-8")
            with self.subTest(invalid=invalid), self.assertRaises(DraftError):
                write_portable(bookfile, out)
            self.assertFalse(out.exists())
        bookfile.write_text(initial, encoding="utf-8")
        source.write_bytes(b"\xc3(")
        with self.assertRaisesRegex(DraftError, "UTF-8"):
            write_portable(bookfile, out)
        self.assertFalse(out.exists())


if __name__ == "__main__":
    unittest.main()
