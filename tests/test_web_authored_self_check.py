import ast
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api.authored_self_check_upload import read_uploaded_authored_self_check
from autobookforge.api.authored_preflight import preflight_authored_manuscript
from autobookforge.api.jobs import JobManager
from autobookforge.core.authored_self_check import SELF_CHECK_MANIFEST_BYTES


ROOT = Path(__file__).resolve().parents[1]


def fixture():
    guide = (ROOT / "docs/AUTHORED-SELF-CHECK.md").read_text(encoding="utf-8")
    fence = chr(96) * 3
    return tuple(guide.split(fence + kind + "\n", 1)[1].split("\n" + fence, 1)[0].encode()
                 for kind in ("text", "json"))


def upload(raw, filename="self-check.json", **changes):
    opts = {"formats": ["epub"], "vertical": False, "llm": False,
            "page_ornament": "chapter", "other_manifest": False}
    return read_uploaded_authored_self_check(BytesIO(raw), filename, **{**opts, **changes})


class WebAuthoredSelfCheckTest(unittest.TestCase):
    def test_bounded_schema_and_route_admission(self):
        _, raw = fixture()
        model = json.loads(raw)
        self.assertEqual(upload(raw).answer, model['answer'])
        for bad in (b"", b"\xff", raw + b" " * SELF_CHECK_MANIFEST_BYTES,
                    b'{"chapter_index":0,"chapter_index":1}', json.dumps({**model, "path": "private.txt"}).encode(),
                    json.dumps({**model, "answer": "not an authored option"}).encode()):
            with self.subTest(size=len(bad)), self.assertRaises(ValueError):
                upload(bad)
        for changes in ({"filename": "../self-check.json"}, {"llm": True}, {"vertical": True}, {"other_manifest": True},
                        {"formats": ["mobi"]}, {"page_ornament": "segment"}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                upload(raw, **changes)
        tree = ast.parse((ROOT / "src/autobookforge/api/routes.py").read_text(encoding="utf-8"))
        route = next(fn for fn in tree.body if isinstance(fn, ast.FunctionDef)
                     and any(isinstance(d, ast.Call) and getattr(d.func, "attr", "") == "post"
                             and d.args[0].value == "/upload" for d in fn.decorator_list))
        code = ast.unparse(route)
        self.assertLess(code.index("read_uploaded_authored_self_check("), code.index("manager.submit(prepare)"))
        self.assertIn("self_check=self_check", code)
        self.assertIn("authored_self_check=self_check", code)


    def test_actual_preflight_stale_hold_and_worker_embeds_authored_answers(self):
        body, raw = fixture()
        check = upload(raw)
        opts = {"formats": ["epub"], "title": "Synthetic", "author": "Author", "llm": False,
                "correct_level": 0, "style": "reviewworksheet", "indent_mode": "space",
                "page_ornament": "chapter", "vertical": False}
        with TemporaryDirectory() as directory:
            out = Path(directory)
            with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                       side_effect=lambda **kw: TemporaryDirectory(dir=out, **kw)):
                for manuscript, ready in ((body, True), (body.replace(check.explanation.encode(), b"Revised."), False)):
                    result = preflight_authored_manuscript(BytesIO(manuscript), "book.txt", opts, self_check=check)
                    self.assertIs(result["ready"], ready)
                    self.assertNotIn(check.explanation, json.dumps(result, ensure_ascii=False))
                    self.assertEqual(list(out.iterdir()), [])
            source = out / "book.txt"
            source.write_bytes(body)
            manager = JobManager()
            job = manager.create(source.name, str(source), {**opts, "output_dir": str(out / "output"),
                                 "cover": False, "font_embed": "none"}, authored_self_check=check)
            self.assertNotIn(check.explanation, json.dumps(job.as_dict(), ensure_ascii=False))
            manager._run(job)
            self.assertEqual(job.status, "done", job.error)
            with ZipFile(job.result["output_files"]["epub"]) as archive:
                self.assertIn(b"ol:has(> li:nth-child(4))", archive.read("EPUB/style/main.css"))
                chapter = ET.fromstring(archive.read(f"EPUB/chap_{check.chapter_index:04d}.xhtml"))
            block = chapter.find(".//{*}section[@class='abf-self-check']")
            self.assertEqual(block.findtext("{*}h2"), check.question)
            self.assertEqual([i.text for i in block.findall("{*}ol/{*}li")], list(check.options))
            detail = block.find("{*}details")
            self.assertNotIn("open", detail.attrib)
            self.assertIn(check.answer, "".join(detail.itertext()))
            self.assertIn(check.explanation, "".join(detail.itertext()))
            self.assertIsNone(chapter.find(".//{*}script"))
            self.assertEqual(source.read_bytes(), body)
