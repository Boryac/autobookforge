from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api.authored_preflight import preflight_authored_manuscript
from autobookforge.api.jobs import JobManager
from autobookforge.core.scholarly_note_manifest import parse_scholarly_note
from autobookforge.core.verse_manifest import parse_authored_verse


LINES = ("Rain crosses the bridge.", "The lamps follow the tide.")
ANCHOR = "Read the author's note for this paragraph."
NOTE = "Editorial context & bracket <sample>."
BODY = ("\n\n".join((*LINES, ANCHOR)) + "\n").encode()
OPTS = {"formats": ["epub"], "llm": False, "vertical": False, "style": "annotatedverse",
        "title": "Reading proof", "author": "Author", "indent_mode": "space",
        "page_ornament": "chapter", "correct_level": 0, "font_embed": "none", "cover": False}


def note_for(anchor):
    return parse_scholarly_note(json.dumps({"chapter_index": 0, "paragraph": anchor,
                                           "label": "[A]", "note": NOTE}).encode())


class WebExactVerseNoteTest(unittest.TestCase):
    def test_pair_receipt_requires_native_success_and_does_not_echo_note(self):
        verse = parse_authored_verse(json.dumps({"chapter_index": 0, "stanzas": [LINES]}).encode())
        note = note_for(ANCHOR)
        with TemporaryDirectory() as directory:
            root = Path(directory)
            with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                       side_effect=lambda **kw: TemporaryDirectory(dir=root, **kw)):
                for rows, poem, foot, expected, pair in (
                    (BODY, verse, note, True, True),
                    (BODY, None, note, True, False),
                    (BODY.replace(ANCHOR.encode(), b"Different paragraph."), verse, note, False, False),
                    (BODY, verse, note_for(LINES[0]), False, False),
                    (BODY + b"\n" + ANCHOR.encode(), verse, note, False, False),
                ):
                    result = preflight_authored_manuscript(BytesIO(rows), "reading.txt", OPTS, verse=poem, note=foot)
                    self.assertIs(result["ready"], expected)
                    self.assertIs(result.get("checked_verse_and_note", False), pair)
                    self.assertNotIn(NOTE, json.dumps(result))
            self.assertEqual(list(root.iterdir()), [])
            source = root / "reading.txt"
            source.write_bytes(BODY)
            manager = JobManager()
            job = manager.create(source.name, str(source), {**OPTS, "output_dir": str(root / "out")},
                                 authored_verse=verse, scholarly_note=note)
            self.assertNotIn(NOTE, json.dumps(job.as_dict()))
            manager._run(job)
            self.assertEqual(job.status, "done", job.error)
            self.assertIsNone(job._scholarly_note)
            self.assertIsNone(job._authored_verse)
            with ZipFile(job.result["output_files"]["epub"]) as archive:
                chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                self.assertIn(b"Poetry and apparatus: stanzas read left to right", archive.read("EPUB/style/main.css"))
            stanza = chapter.find(".//{*}div[@class='authored-verse']")
            self.assertEqual([span.text for span in stanza.findall(".//{*}span")], list(LINES))
            cite = chapter.find(".//{*}a[@role='doc-noteref']")
            foot = chapter.find(".//{*}aside[@role='doc-footnote']")
            self.assertEqual(cite.get("href"), "#" + foot.get("id"))
            self.assertEqual(foot.find(".//{*}a").get("href"), "#" + cite.get("id"))
            self.assertIn(NOTE, "".join(foot.itertext()))
            self.assertEqual(source.read_bytes(), BODY)
