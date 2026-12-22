import ast
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api import authored_preflight, jobs

PLAN = {"chapter_index": 0, "paragraph": "Read the source paragraph.",
        "note": "Keep <source> & context."}
ROWS = (PLAN["paragraph"], PLAN["note"])
BODY = ("\n\n".join(("第一章 观测记录", "Introductory text.", *ROWS, "Closing paragraph."))).encode()
OPT = {"formats": ["epub"], "llm": False, "vertical": False, "style": "marginal",
       "title": "Sidenote sample", "author": "Author", "indent_mode": "space",
       "page_ornament": "chapter", "correct_level": 0, "font_embed": "none", "cover": False}


class WebAuthoredSidenoteTest(unittest.TestCase):
    def load(self, data=PLAN, name="sidenote.json", **options):
        from autobookforge.api import authored_sidenote_upload
        opts = {"formats": ["epub"], "llm": False, "vertical": False,
                "page_ornament": "chapter", "other_manifest": False}
        data = data if isinstance(data, bytes) else json.dumps(data).encode()
        return authored_sidenote_upload.read_uploaded_authored_sidenote(BytesIO(data), name, **{**opts, **options})

    def test_bounded_exact_manifest_before_job(self):
        self.assertEqual(self.load().note, PLAN["note"])
        for raw in (b"", b" " * (16 * 1024 + 1), b'{"title":"a","title":"b"}',
                    {**PLAN, "note": PLAN["paragraph"]}, {**PLAN, "chapter_index": True}):
            with self.assertRaises(ValueError):
                self.load(raw)
        for opts in ({"name": "../steps.json"}, {"llm": True}, {"vertical": True},
                     {"page_ornament": "segment"}, {"formats": ["mobi"]}, {"other_manifest": True}):
            with self.assertRaises(ValueError):
                self.load(**opts)
        source = Path(__file__).resolve().parents[1] / "src/autobookforge/api/routes.py"
        code = ast.unparse(ast.parse(source.read_text(encoding="utf-8")))
        self.assertLess(code.index("sidenote = read_uploaded_authored_sidenote("), code.index("manager.submit(prepare)"))
        self.assertIn("authored_sidenote=sidenote", code)

    def test_no_export_and_exact_native_worker(self):
        from autobookforge.core.authored_sidenote import parse_authored_sidenote
        sidenote = parse_authored_sidenote(json.dumps(PLAN).encode())
        for draft, ready in ((BODY, True), (BODY.replace(PLAN["note"].encode(), b"Wrong."), False),
                             (BODY + b"\n\n" + "\n".join(ROWS).encode(), False)):
            result = authored_preflight.preflight_authored_manuscript(
                BytesIO(draft), "sample.txt", OPT, sidenote=sidenote)
            self.assertIs(result["ready"], ready)
            self.assertNotIn(PLAN["note"], json.dumps(result))
        with TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "sample.txt"
            source.write_bytes(BODY)
            manager = jobs.JobManager()
            job = manager.create(source.name, str(source), {**OPT, "output_dir": str(root / "out")},
                                 authored_sidenote=sidenote)
            self.assertNotIn(PLAN["note"], json.dumps(job.as_dict()))
            manager._run(job)
            self.assertEqual(job.status, "done", job.error)
            self.assertIsNone(job._authored_sidenote)
            with ZipFile(job.result["output_files"]["epub"]) as archive:
                chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
            block = chapter.find(".//{*}div[@class='abf-sidenote']")
            cite = block.find(".//{*}a[@id='abf-sidenote-ref']")
            note = block.find(".//{*}aside[@role='note']")
            self.assertEqual(cite.get("href"), "#" + note.get("id"))
            self.assertEqual(note.find(".//{*}a").get("href"), "#" + cite.get("id"))
            self.assertEqual(list(note.findall("{*}p"))[1].text, PLAN["note"])
            self.assertEqual("".join(chapter.itertext()).count(PLAN["note"]), 1)
            self.assertEqual(source.read_bytes(), BODY)
