import ast
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api.annal_upload import read_uploaded_annal
from autobookforge.api.authored_preflight import MANUSCRIPT_MAX_BYTES, preflight_authored_manuscript
from autobookforge.api.jobs import JobManager
from autobookforge.api.upload_storage import WEB_SOURCE_LIMIT_BYTES
from autobookforge.core.annals_manifest import ANNAL_MANIFEST_LIMIT


ROOT=Path(__file__).resolve().parents[1]


def fixture():
    guide=(ROOT/"docs/AUTHORED-ANNALS.md").read_text(encoding="utf-8")
    fence=chr(96)*3
    return tuple(guide.split(fence+kind+"\n",1)[1].split("\n"+fence,1)[0].encode()
                 for kind in ("text","json"))


def pick(raw, filename="annal.json", **changes):
    opts={"formats":["epub"],"llm":False,"page_ornament":"chapter","other_manifest":False}
    return read_uploaded_annal(BytesIO(raw),filename,**{**opts,**changes})


class WebAuthoredAnnalTest(unittest.TestCase):
    def test_bounded_manifest_and_source_budget_wiring(self):
        _, raw=fixture()
        data=json.loads(raw)
        self.assertEqual(pick(raw).date,data["date"])
        for invalid in (b"",b"\xff",b'{"date":"x","date":"y"}',raw+b" "*ANNAL_MANIFEST_LIMIT,
                        json.dumps({**data,"hidden":"PRIVATE VALUE"}).encode()):
            with self.assertRaises(ValueError) as held:
                pick(invalid)
            self.assertNotIn("PRIVATE VALUE",str(held.exception))
        for invalid in ({"filename":"../annal.json"},{"formats":["mobi"]},{"llm":True},
                        {"page_ornament":"segment"},{"other_manifest":True}):
            with self.assertRaises(ValueError):
                pick(raw,**invalid)
        tree=ast.parse((ROOT/"src/autobookforge/api/routes.py").read_text(encoding="utf-8"))
        fn={n.name:n for n in tree.body if isinstance(n,ast.FunctionDef)}
        route=next(node for node in fn.values() if any(
            isinstance(d,ast.Call) and getattr(d.func,"attr","")=="post" and d.args[0].value=="/upload"
            for d in node.decorator_list))
        upload=ast.unparse(route)
        self.assertIn("'max_source_bytes': WEB_SOURCE_LIMIT_BYTES",upload)
        self.assertIn("annal_record=annal",upload)
        self.assertNotIn("max_source_bytes",ast.unparse(fn["convert_local"]))

    def test_native_preflight_stale_hold_and_real_worker_in_both_orientations(self):
        body,raw=fixture()
        annal=pick(raw)
        opts={"formats":["epub"],"title":"Synthetic annals","author":"Author","llm":False,
              "correct_level":0,"style":"gazetteer","indent_mode":"space","page_ornament":"chapter","vertical":False}
        with TemporaryDirectory() as directory:
            root=Path(directory)
            with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                       side_effect=lambda **kw: TemporaryDirectory(dir=root,**kw)):
                for vertical in (False,True):
                    self.assertTrue(preflight_authored_manuscript(BytesIO(body),"book.txt",
                        {**opts,"vertical":vertical},annal=annal)["ready"])
                modified=body.replace(annal.record.encode(),b"Alternative.")
                self.assertFalse(preflight_authored_manuscript(BytesIO(modified),"book.txt",opts,annal=annal)["ready"])
            self.assertEqual(list(root.iterdir()),[])
            source=root/"book.txt"
            source.write_bytes(body)
            manager=JobManager()
            for vertical in (False,True):
                worker={**opts,"output_dir":str(root/str(vertical)),"vertical":vertical,
                        "cover":False,"font_embed":"none","max_source_bytes":WEB_SOURCE_LIMIT_BYTES}
                job=manager.create(source.name,str(source),worker,annal_record=annal)
                self.assertNotIn(annal.editorial_note,json.dumps(job.as_dict(),ensure_ascii=False))
                manager._run(job)
                self.assertEqual(job.status,"done",job.error)
                with ZipFile(job.result["output_files"]["epub"]) as artifact:
                    root_doc=ET.fromstring(artifact.read("EPUB/chap_0000.xhtml"))
                    spine=ET.fromstring(artifact.read("EPUB/content.opf")).find("{*}spine")
                    self.assertEqual(spine.get("page-progression-direction"),"rtl" if vertical else None)
                record=root_doc.find(".//{*}article[@class='annal-entry']")
                self.assertEqual([node.text for node in record],[annal.date,annal.record,annal.editorial_note])
            blocked=manager.create(source.name,str(source),{**worker,"max_source_bytes":len(body)-1},
                                   annal_record=annal)
            manager._run(blocked)
            self.assertEqual(blocked.status,"error")
            self.assertIsNone(blocked.result)
            self.assertEqual(source.read_bytes(),body)

    def test_dry_run_passes_exact_source_budget_to_native_pipeline(self):
        body,raw=fixture()
        options={"formats":["epub"],"title":"Synthetic","author":"Author","llm":False,"correct_level":0,
                 "style":"gazetteer","indent_mode":"space","page_ornament":"chapter","vertical":False}
        with patch("autobookforge.api.authored_preflight.AutoBookPipeline") as pipe:
            pipe.return_value.run.return_value.success=True
            self.assertTrue(preflight_authored_manuscript(BytesIO(body),"book.txt",options,annal=pick(raw))["ready"])
            passed=pipe.return_value.run.call_args.args[1]
            self.assertEqual(passed.max_source_bytes,MANUSCRIPT_MAX_BYTES)
            self.assertTrue(passed.dry_run)
