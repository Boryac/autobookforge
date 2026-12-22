"""Narrow, explicit Studio draft to native scaffold boundary."""
import json
from pathlib import Path
import tempfile
import tomllib
import unittest

from studio_draft_to_bookfile import DraftError, create_scaffold, prepare


def draft(chapters):
    content = []
    for ci, (title, blocks) in enumerate(chapters, 1):
        content.append({"id": f"studio-id-{ci}", "title": title, "blocks": blocks,
                        "word_count": sum(len(b["text"]) for b in blocks)})
    return {"schema": "autobookforge.studio-draft.v1",
            "ast": {"title": 'A "portable" book', "author": "A. Author", "language": "en-US",
                    "source_kind": "studio", "source_encoding": None, "encoding_confidence": None,
                    "chapters": content, "total_blocks": sum(len(ch["blocks"]) for ch in content),
                    "word_count": sum(ch["word_count"] for ch in content)},
            "options": {"preset": "literary", "formats": ["epub"], "base_font_size": None,
                        "vertical": True, "enable_ruby": True, "enable_bilingual": False, "palette": 2,
                        "art_direction": None, "cost_tier": "L1", "emit_artwork": True}}


def payload(value):
    return json.dumps(value, ensure_ascii=False).encode()


def paragraph(text):
    return {"kind": "paragraph", "text": text}


def heading(text):
    return {"kind": "heading", "level": 1, "text": text}


class StudioDraftBookfileTest(unittest.TestCase):
    def test_plain_chapter_preserves_body_metadata_and_color_settings(self):
        original = draft([("章名", [paragraph("First 🦉 paragraph."), paragraph("Another  paragraph.")])])
        built = prepare(payload(original))
        data = tomllib.loads(built.bookfile)
        self.assertEqual(data["book"], {"title": 'A "portable" book', "author": "A. Author", "language": "en-US"})
        self.assertEqual(data["style"]["base_font_size"], 17)
        self.assertEqual(data["chapters"], [{"source": "manuscript.txt", "title": "章名"}])
        self.assertTrue(data["layout"]["vertical"])
        self.assertEqual(data["visual"]["palette"], 2)
        self.assertEqual(data["visual"]["cost_tier"], "L0")
        self.assertFalse(data["visual"]["allow_noncommercial"])
        self.assertFalse(data["visual"]["emit_artwork"])
        self.assertEqual(built.body, "First 🦉 paragraph.\n\nAnother  paragraph.\n")

    def test_multi_chapter_uses_only_existing_exact_title_headings(self):
        original = draft([("First", [heading("First"), paragraph("First prose.")]),
                          ("Second", [heading("Second"), paragraph("Second prose.")])])
        built = prepare(payload(original))
        self.assertEqual(built.body, "# First\n\nFirst prose.\n\n# Second\n\nSecond prose.\n")
        self.assertEqual(tomllib.loads(built.bookfile)["chapters"], [{"source": "manuscript.txt"}])
        original["ast"]["chapters"][1]["blocks"][0] = {"kind": "heading", "level": 2, "text": "Second"}
        with self.assertRaisesRegex(DraftError, "existing H1"):
            prepare(payload(original))

    def test_refuses_loss_and_unknown_fields(self):
        for block in (paragraph(" Leading"), paragraph("line\nbreak"), paragraph("第一章 不是标题"),
                      paragraph("# raw marker"), {"kind": "quote", "text": "quoted"},
                      {"kind": "separator", "text": "***"}, {"kind": "paragraph", "text": "opaque", "image": "x"}):
            with self.subTest(block=block), self.assertRaises(DraftError):
                prepare(payload(draft([("First", [block])])))
        original = draft([("First", [paragraph("Body")])])
        original["options"]["allow_noncommercial"] = True
        with self.assertRaisesRegex(DraftError, "settings"):
            prepare(payload(original))
        del original["options"]["allow_noncommercial"]
        original["options"]["out_dir"] = "C:/work"
        with self.assertRaisesRegex(DraftError, "settings"):
            prepare(payload(original))
        with self.assertRaisesRegex(DraftError, "Duplicate"):
            prepare(b'{"schema":"a","\\u0073chema":"b"}')
        with self.assertRaisesRegex(DraftError, "UTF-8"):
            prepare(b"\xc3(")

    def test_exclusive_writes_and_failure_do_not_touch_original_or_existing_target(self):
        with tempfile.TemporaryDirectory() as name:
            base = Path(name)
            source = base / "source.json"
            raw = payload(draft([("One", [paragraph("Ordinary body")])]))
            source.write_bytes(raw)
            dest = base / "new"
            create_scaffold(source, dest)
            self.assertEqual(sorted(p.name for p in dest.iterdir()), ["Bookfile.toml", "manuscript.txt"])
            self.assertEqual((dest / "manuscript.txt").read_bytes(), b"\xef\xbb\xbfOrdinary body\n")
            bookfile = (dest / "Bookfile.toml").read_bytes()
            with self.assertRaises(FileExistsError):
                create_scaffold(source, dest)
            self.assertEqual((dest / "Bookfile.toml").read_bytes(), bookfile)
            self.assertEqual(source.read_bytes(), raw)
            invalid = base / "invalid.json"
            invalid.write_bytes(b'{}')
            with self.assertRaises(DraftError):
                create_scaffold(invalid, base / "never-created")
            self.assertFalse((base / "never-created").exists())


if __name__ == "__main__":
    unittest.main()
