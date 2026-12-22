import ast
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
from autobookforge.api.public_history_upload import read_uploaded_public_history
from autobookforge.core.public_edition_history import HISTORY_MANIFEST_LIMIT


ROOT = Path(__file__).resolve().parents[1]
MODEL = {"schema":"autobookforge.public-edition-history.v1","public":True,"entries":[
    {"version":"1.0","date":"2026-01-01","changes":["公开初版。"]},
    {"version":"1.1","date":"2026-05-03","changes":["补充公开注释。","以 <文字> 引用。"]},
]}


def pick(data=MODEL, filename="history.json", **options):
    opts={"formats":["epub"],"vertical":False,"llm":False,"page_ornament":"chapter","other_manifest":False}
    raw=data if isinstance(data,bytes) else json.dumps(data,ensure_ascii=False).encode()
    return read_uploaded_public_history(BytesIO(raw),filename,**{**opts,**options})


class WebPublicHistoryTest(unittest.TestCase):
    def test_strict_public_only_exception_does_not_echo_private_content(self):
        self.assertEqual([row.version for row in pick().entries],["1.0","1.1"])
        for invalid in (
            {**MODEL,"public":False},{**MODEL,"public":1},{**MODEL,"internal":"PRIVATE SECRET"},
            {**MODEL,"entries":[{**MODEL["entries"][0],"path":"PRIVATE SECRET"},MODEL["entries"][1]]},
            {**MODEL,"entries":list(reversed(MODEL["entries"]))},
            {**MODEL,"entries":[{**MODEL["entries"][0],"date":"2026-02-30"},MODEL["entries"][1]]},
            b'{"public":true,"public":false}',b" "*HISTORY_MANIFEST_LIMIT+b"{}",
        ):
            with self.subTest(raw=type(invalid).__name__), self.assertRaises(ValueError) as caught:
                pick(invalid)
            self.assertNotIn("PRIVATE SECRET",str(caught.exception))
        for kwargs in ({"filename":"../history.json"},{"vertical":True},{"llm":True},{"other_manifest":True},
                       {"formats":["epub","mobi"]},{"page_ornament":"segment"}):
            with self.assertRaises(ValueError):
                pick(**kwargs)
        tree=ast.parse((ROOT/"src/autobookforge/api/routes.py").read_text(encoding="utf-8"))
        route=next(node for node in tree.body if isinstance(node,ast.FunctionDef) and any(
            isinstance(d,ast.Call) and getattr(d.func,"attr","")=="post" and d.args[0].value=="/upload"
            for d in node.decorator_list))
        code=ast.unparse(route)
        self.assertLess(code.index("if not authored_preflight and (not public_history_confirmed):"),
                        code.index("manager.submit(prepare)"))
        self.assertIn("public_edition_history=history",code)

    def test_actual_preflight_reports_count_only_and_worker_appends_explicit_nav_leaf(self):
        history=pick()
        body="第一章 初潮\n\n这是用于测试的第一章正文。\n\n第二章 回望\n\n这是用于测试的第二章正文。".encode()
        opts={"formats":["epub"],"title":"Synthetic","author":"Author","llm":False,"correct_level":0,
              "style":"literary","indent_mode":"space","page_ornament":"chapter","vertical":False}
        with TemporaryDirectory() as directory:
            root=Path(directory)
            with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                       side_effect=lambda **kw: TemporaryDirectory(dir=root,**kw)):
                pre=preflight_authored_manuscript(BytesIO(body),"book.txt",opts,history=history)
            self.assertTrue(pre["ready"])
            self.assertEqual(pre["checked_public_history_entries"],2)
            self.assertNotIn(MODEL["entries"][0]["changes"][0],json.dumps(pre,ensure_ascii=False))
            self.assertEqual(list(root.iterdir()),[])
            source=root/"book.txt"
            source.write_bytes(body)
            manager=JobManager()
            common={**opts,"cover":False,"font_embed":"none"}
            for selected in (False,True):
                job=manager.create(source.name,str(source),{**common,"output_dir":str(root/str(selected))},
                                   public_edition_history=history if selected else None)
                self.assertNotIn(MODEL["entries"][0]["changes"][0],json.dumps(job.as_dict(),ensure_ascii=False))
                manager._run(job)
                self.assertEqual(job.status,"done",job.error)
                self.assertIsNone(job._public_edition_history)
                with ZipFile(job.result["output_files"]["epub"]) as artifact:
                    member="EPUB/abf-edition-history.xhtml"
                    self.assertEqual(member in artifact.namelist(),selected)
                    if selected:
                        chapter=ET.fromstring(artifact.read(member))
                        self.assertEqual([n.text for n in chapter.findall(".//{*}h2")],["1.0","1.1"])
                        self.assertEqual([n.text for n in chapter.findall(".//{*}ul/{*}li")],
                                         [x for item in MODEL["entries"] for x in item["changes"]])
                        nav=ET.fromstring(artifact.read("EPUB/nav.xhtml"))
                        self.assertEqual([a.attrib.get("href") for a in nav.findall(".//{*}a")].count(
                                         "abf-edition-history.xhtml"),1)
            self.assertEqual(source.read_bytes(),body)
