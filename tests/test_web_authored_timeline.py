import ast
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api.authored_timeline_upload import read_uploaded_authored_timeline
from autobookforge.api.authored_preflight import preflight_authored_manuscript
from autobookforge.api.jobs import JobManager
from autobookforge.core.authored_timeline import TIMELINE_MANIFEST_BYTES


ROOT = Path(__file__).resolve().parents[1]


def fixture():
    guide = (ROOT / "docs/AUTHORED-TIMELINE.md").read_text(encoding="utf-8")
    fence = chr(96) * 3
    return tuple(guide.split(fence + kind + "\n", 1)[1].split("\n" + fence, 1)[0].encode()
                 for kind in ("text", "json"))


def upload(raw, filename="timeline.json", **changes):
    opts = {"formats": ["epub"], "vertical": False, "llm": False,
            "page_ornament": "chapter", "other_manifest": False}
    return read_uploaded_authored_timeline(BytesIO(raw), filename, **{**opts, **changes})


class WebAuthoredTimelineTest(unittest.TestCase):
    def test_bounded_schema_and_route_admission(self):
        _, raw = fixture()
        model = json.loads(raw)
        self.assertEqual(upload(raw).title, model['title'])
        for bad in (b"", b"\xff", raw + b" " * TIMELINE_MANIFEST_BYTES,
                    b'{"chapter_index":0,"chapter_index":1}', json.dumps({**model, "path": "private.txt"}).encode(),
                    json.dumps({**model, "events": [{"date_label": "", "event": "one"}] * 2}).encode()):
            with self.subTest(size=len(bad)), self.assertRaises(ValueError):
                upload(bad)
        for changes in ({"filename": "../timeline.json"}, {"llm": True}, {"vertical": True}, {"other_manifest": True},
                        {"formats": ["mobi"]}, {"page_ornament": "segment"}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                upload(raw, **changes)
        tree = ast.parse((ROOT / "src/autobookforge/api/routes.py").read_text(encoding="utf-8"))
        route = next(fn for fn in tree.body if isinstance(fn, ast.FunctionDef)
                     and any(isinstance(d, ast.Call) and getattr(d.func, "attr", "") == "post"
                             and d.args[0].value == "/upload" for d in fn.decorator_list))
        code = ast.unparse(route)
        self.assertLess(code.index("read_uploaded_authored_timeline("), code.index("manager.submit(prepare)"))
        self.assertIn("timeline=timeline", code)
        self.assertIn("authored_timeline=timeline", code)



    def test_actual_preflight_stale_hold_and_worker_preserves_authored_order(self):
        body, raw = fixture()
        timeline = upload(raw)
        opts = {"formats": ["epub"], "title": "Synthetic", "author": "Author", "llm": False,
                "correct_level": 0, "style": "chronograph", "indent_mode": "space",
                "page_ornament": "chapter", "vertical": False}
        with TemporaryDirectory() as directory:
            out = Path(directory)
            with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                       side_effect=lambda **kw: TemporaryDirectory(dir=out, **kw)):
                for manuscript, ready in ((body, True), (body.replace(timeline.events[0].event.encode(), b"Revised."), False)):
                    result = preflight_authored_manuscript(BytesIO(manuscript), "book.txt", opts, timeline=timeline)
                    self.assertIs(result["ready"], ready)
                    self.assertNotIn(timeline.events[0].event, json.dumps(result, ensure_ascii=False))
                    self.assertEqual(list(out.iterdir()), [])
            source = out / "book.txt"
            source.write_bytes(body)
            manager = JobManager()
            job = manager.create(source.name, str(source), {**opts, "output_dir": str(out / "output"),
                                 "cover": False, "font_embed": "none"}, authored_timeline=timeline)
            self.assertNotIn(timeline.events[0].event, json.dumps(job.as_dict(), ensure_ascii=False))
            manager._run(job)
            self.assertEqual(job.status, "done", job.error)
            with ZipFile(job.result["output_files"]["epub"]) as archive:
                chapter = ET.fromstring(archive.read(f"EPUB/chap_{timeline.chapter_index:04d}.xhtml"))
                self.assertIn(b"Chronograph", archive.read("EPUB/style/main.css"))
            block = chapter.find(".//{*}section[@class='abf-timeline']")
            self.assertEqual(block.findtext("{*}h2"), timeline.title)
            rows = block.findall(".//{*}ol/{*}li")
            self.assertEqual([(r.findtext(".//{*}span"), r.findtext(".//{*}p")) for r in rows],
                             [(item.date_label, item.event) for item in timeline.events])
            self.assertEqual(source.read_bytes(), body)
