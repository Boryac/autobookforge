import json
import re
import tempfile
import unittest
from pathlib import Path
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api.jobs import JobManager
from autobookforge.core.verse_manifest import parse_authored_verse


from autobookforge.core.scholarly_note_manifest import SCHOLARLY_NOTE_MAX_BYTES, parse_scholarly_note


class ComposedNoteWebWorkerTests(unittest.TestCase):
    def test_manifest_rejects_oversize_duplicate_and_extra_path(self):
        for payload in (
            b"x" * (SCHOLARLY_NOTE_MAX_BYTES + 1),
            b'{"chapter_index":0,"chapter_index":1,"stanzas":[["a","b"]]}',
            b'{"chapter_index":0,"paragraph":"p","label":"1","note":"n","path":"local.json"}',
        ):
            with self.subTest(size=len(payload)), self.assertRaises(ValueError):
                parse_scholarly_note(payload)

    def test_real_worker_preserves_stanzas_without_serializing_manifest(self):
        doc = (Path(__file__).resolve().parents[1] / "docs/AUTHORED-VERSE.md").read_text(encoding="utf-8")
        fence = chr(96) * 3
        body = doc.split(fence + "text\n", 1)[1].split("\n" + fence, 1)[0]
        raw = doc.split(fence + "json\n", 1)[1].split("\n" + fence, 1)[0]
        verse = parse_authored_verse(raw.encode("utf-8"))
        anchor = body.strip().splitlines()[-1]
        note = parse_scholarly_note(json.dumps({
            "chapter_index": 0, "paragraph": anchor, "label": "1", "note": "Synthetic scholarly note.",
        }).encode())
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            manuscript = root / "verse.txt"
            manuscript.write_text(body, encoding="utf-8")
            manager = JobManager()
            job = manager.create("verse.txt", str(manuscript), {
                "output_dir": str(root / "output"), "correct_level": 0,
                "cover": False, "font_embed": "none", "formats": ["epub"],
            }, authored_verse=verse, scholarly_note=note)
            self.assertNotIn("authored_verse", job.as_dict()["options"])
            self.assertNotIn(verse.stanzas[0][0], json.dumps(job.as_dict(), ensure_ascii=False))
            self.assertNotIn(note.note, json.dumps(job.as_dict(), ensure_ascii=False))
            manager._run(job)
            self.assertEqual(job.status, "done", job.error)
            with ZipFile(job.result["output_files"]["epub"]) as archive:
                chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
            stanzas = chapter.findall(".//{*}p[@class='verse-stanza']")
            self.assertEqual(tuple(tuple(x.text for x in stanza.findall("{*}span")) for stanza in stanzas), verse.stanzas)
            ref = chapter.find(".//{*}a[@id='abf-note-ref-001']")
            aside = chapter.find(".//{*}aside[@id='abf-note-001']")
            self.assertEqual(ref.get("href"), "#" + aside.get("id"))
            self.assertEqual(aside.find(".//{*}a").get("href"), "#" + ref.get("id"))
            self.assertIn(note.note, "".join(aside.itertext()))
