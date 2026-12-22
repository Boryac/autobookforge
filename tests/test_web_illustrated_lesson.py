import ast
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from struct import pack
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api.authored_preflight import preflight_authored_manuscript
from autobookforge.api.illustrated_lesson_upload import read_uploaded_illustrated_lesson
from autobookforge.api.jobs import JobManager
from test_inline_epub_figure import png


ROOT = Path(__file__).resolve().parents[1]


def fixture():
    guide = (ROOT / "docs/ILLUSTRATED-READING-LESSON.md").read_text(encoding="utf-8")
    fence = chr(96) * 3
    def sample(kind):
        return guide.split(fence + kind + "\n", 1)[1].split("\n" + fence, 1)[0]
    blob = png((640,320))
    return sample("text").encode(), json.loads(sample("json").replace("PNG_SHA256",sha256(blob).hexdigest())), blob


def pick(plan, image, *, name="lesson.png", raw=None, **options):
    opts = {"formats":["epub"], "vertical":False, "llm":False, "page_ornament":"chapter", "other_manifest":False}
    if raw is None:
        raw = json.dumps(plan,ensure_ascii=False).encode()
    return read_uploaded_illustrated_lesson(("lesson.json",BytesIO(raw)),
        None if image is None else (name,BytesIO(image)), **{**opts,**options})


class WebIllustratedLessonTest(unittest.TestCase):
    def test_exact_paired_receipt_bounds_and_route_wiring(self):
        _, plan, blob = fixture()
        self.assertEqual(pick(plan,blob).figure.png,blob)
        for other_plan,img,kw in [
            (plan,None,{}),(plan,blob,{"name":"Lesson.png"}),(plan,blob,{"name":"../lesson.png"}),
            ({**plan,"png":"CON.png"},blob,{"name":"CON.png"}),(plan,blob+b"x",{}),
            (plan,blob+b" "*(2*1024*1024),{}),(plan,blob,{"raw":b'{"png":"lesson.png","png":"lesson.png"}'}),
            (plan,blob,{"vertical":True}),(plan,blob,{"llm":True}),(plan,blob,{"other_manifest":True}),
            (plan,blob,{"formats":["epub","mobi"]}),
        ]:
            with self.subTest(options=kw), self.assertRaises(ValueError):
                pick(other_plan,img,**kw)
        oversized_header = blob[:16]+pack(">II",3000,2000)+blob[24:]
        with self.assertRaises(ValueError):
            pick({**plan,"sha256":sha256(oversized_header).hexdigest()},oversized_header)
        tree = ast.parse((ROOT / "src/autobookforge/api/routes.py").read_text(encoding="utf-8"))
        route = next(fn for fn in tree.body if isinstance(fn, ast.FunctionDef)
                     and any(isinstance(d,ast.Call) and getattr(d.func,"attr","")=="post"
                             and d.args[0].value=="/upload" for d in fn.decorator_list))
        code = ast.unparse(route)
        self.assertLess(code.index("read_uploaded_illustrated_lesson("),code.index("manager.submit(prepare)"))
        self.assertIn("illustrated_lesson=lesson",code)

    def test_real_preflight_no_output_exact_worker_epub_and_terminal_image_release(self):
        body,plan,blob=fixture()
        opts = {"formats":["epub"],"title":"Synthetic reading","author":"Author","llm":False,
                "correct_level":0,"style":"readalong","indent_mode":"space","page_ornament":"chapter","vertical":False}
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            def scratch_dir(**kw):
                return TemporaryDirectory(dir=root,**kw)
            with patch("autobookforge.api.illustrated_lesson_upload.TemporaryDirectory",side_effect=scratch_dir):
                lesson=pick(plan,blob)
            self.assertEqual(list(root.iterdir()),[])
            with patch("autobookforge.api.authored_preflight.TemporaryDirectory",side_effect=scratch_dir):
                passed=preflight_authored_manuscript(BytesIO(body),"book.txt",opts,lesson=lesson)
                stale=preflight_authored_manuscript(BytesIO(body.replace(plan["parent"].encode(),b"Changed.")),
                                                   "book.txt",opts,lesson=lesson)
            self.assertTrue(passed["ready"])
            self.assertEqual(passed["checked_lesson_png_sha256"],plan["sha256"])
            self.assertFalse(stale["ready"])
            self.assertNotIn("checked_lesson_png_sha256",stale)
            self.assertEqual(list(root.iterdir()),[])
            source=root/"book.txt"
            source.write_bytes(body)
            manager=JobManager()
            full={**opts,"output_dir":str(root/"output"),"cover":False,"font_embed":"none"}
            job=manager.create(source.name,str(source),full,illustrated_lesson=lesson)
            self.assertNotIn(plan["parent"],json.dumps(job.as_dict(),ensure_ascii=False))
            manager._run(job)
            self.assertEqual(job.status,"done",job.error)
            self.assertIsNone(job._illustrated_lesson)
            with ZipFile(job.result["output_files"]["epub"]) as artifact:
                self.assertEqual(artifact.read("EPUB/images/illustrated-lesson.png"),blob)
                self.assertIn(b"div.abf-illustrated-lesson { display: block;",artifact.read("EPUB/style/main.css"))
                chapter=ET.fromstring(artifact.read("EPUB/chap_0000.xhtml"))
            block=chapter.find(".//{*}div[@class='abf-illustrated-lesson']")
            zones=block.findall(".//{*}section/{*}p")
            self.assertEqual([z.text for z in zones],[plan["child"],plan["parent"]])
            failed=manager.create(source.name,str(source),full,illustrated_lesson=lesson)
            with patch("autobookforge.api.jobs.threading.Thread.start",side_effect=RuntimeError("not started")):
                manager.run_async(failed)
            self.assertEqual(failed.status,"error")
            self.assertIsNone(failed._illustrated_lesson)
            self.assertEqual(source.read_bytes(),body)
