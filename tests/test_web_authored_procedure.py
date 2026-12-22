import ast
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api import authored_preflight, jobs

PLAN = {"chapter_index": 0, "title": "Prepare observation",
        "preparation": ["Read the note."], "steps": ["Open the notebook.", "Write & save."],
        "verification": "Check <saved> text.", "caution": "Keep the original."}
ROWS = (PLAN["title"], *PLAN["preparation"], *PLAN["steps"], PLAN["verification"], PLAN["caution"])
BODY = ("\n\n".join(("第一章 观测记录", "Introductory text.", *ROWS, "Closing paragraph."))).encode()
OPT = {"formats": ["epub"], "llm": False, "vertical": False, "style": "stepmanual",
       "title": "Procedure sample", "author": "Author", "indent_mode": "space",
       "page_ornament": "chapter", "correct_level": 0, "font_embed": "none", "cover": False}


class WebAuthoredProcedureTest(unittest.TestCase):
    def load(self, data=PLAN, name="procedure.json", **options):
        from autobookforge.api import authored_procedure_upload
        opts = {"formats": ["epub"], "llm": False, "vertical": False,
                "page_ornament": "chapter", "other_manifest": False}
        data = data if isinstance(data, bytes) else json.dumps(data).encode()
        return authored_procedure_upload.read_uploaded_authored_procedure(BytesIO(data), name, **{**opts, **options})

    def test_bounded_exact_manifest_before_job(self):
        self.assertEqual(self.load().steps, tuple(PLAN["steps"]))
        for raw in (b"", b" " * (16 * 1024 + 1), b'{"title":"a","title":"b"}',
                    {**PLAN, "steps": ["One"]}, {**PLAN, "chapter_index": True}):
            with self.assertRaises(ValueError):
                self.load(raw)
        for opts in ({"name": "../steps.json"}, {"llm": True}, {"vertical": True},
                     {"page_ornament": "segment"}, {"formats": ["mobi"]}, {"other_manifest": True}):
            with self.assertRaises(ValueError):
                self.load(**opts)
        source = Path(__file__).resolve().parents[1] / "src/autobookforge/api/routes.py"
        code = ast.unparse(ast.parse(source.read_text(encoding="utf-8")))
        self.assertLess(code.index("procedure = read_uploaded_authored_procedure("), code.index("manager.submit(prepare)"))
        self.assertIn("authored_procedure=procedure", code)

    def test_no_export_and_exact_native_worker(self):
        from autobookforge.core.authored_procedure import parse_authored_procedure
        procedure = parse_authored_procedure(json.dumps(PLAN).encode())
        for draft, ready in ((BODY, True), (BODY.replace(b"Write & save.", b"Wrong."), False),
                             (BODY + b"\n\n" + "\n".join(ROWS).encode(), False)):
            result = authored_preflight.preflight_authored_manuscript(
                BytesIO(draft), "sample.txt", OPT, procedure=procedure)
            self.assertIs(result["ready"], ready)
            self.assertNotIn(PLAN["caution"], json.dumps(result))
        with TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "sample.txt"
            source.write_bytes(BODY)
            manager = jobs.JobManager()
            job = manager.create(source.name, str(source), {**OPT, "output_dir": str(root / "out")},
                                 authored_procedure=procedure)
            self.assertNotIn(PLAN["caution"], json.dumps(job.as_dict()))
            manager._run(job)
            self.assertEqual(job.status, "done", job.error)
            self.assertIsNone(job._authored_procedure)
            with ZipFile(job.result["output_files"]["epub"]) as archive:
                chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
            section = chapter.find(".//{*}section[@class='abf-procedure']")
            self.assertEqual([li.text for li in section.findall(".//{*}ol/{*}li")], PLAN["steps"])
            self.assertEqual(section.find(".//{*}aside/{*}p").text, PLAN["caution"])
            self.assertEqual(source.read_bytes(), BODY)
