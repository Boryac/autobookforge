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
from autobookforge.api.reference_table_upload import read_uploaded_reference_table
from autobookforge.core.reference_table import REFERENCE_TABLE_MANIFEST_BYTES


class WebReferenceTableTest(unittest.TestCase):
    def fixture(self):
        root=Path(__file__).resolve().parents[1]
        doc=(root/"docs/AUTHORED-REFERENCE-TABLE.md").read_text(encoding="utf-8")
        fence=chr(96)*3
        return (doc.split(fence+"text\n",1)[1].split("\n"+fence,1)[0].encode("utf-8"),
                doc.split(fence+"json\n",1)[1].split("\n"+fence,1)[0].encode("utf-8"))

    def read(self, raw, *, filename="table.json", **changes):
        opts={"formats":["epub"],"vertical":False,"llm":False,"page_ornament":"chapter","other_manifest":False}
        return read_uploaded_reference_table(BytesIO(raw),filename,**{**opts,**changes})

    def test_validates_bounded_schema_before_worker_or_stage(self):
        _,raw=self.fixture()
        self.assertTrue(self.read(raw).caption)
        table=json.loads(raw)
        for variant in (b"",b"\xff",raw+b" "*REFERENCE_TABLE_MANIFEST_BYTES,
                        raw.replace(b'"chapter_index": 0',b'"chapter_index": 0, "chapter_index": 1'),
                        json.dumps({**table,"path":"C:/private/hostname"}).encode(),
                        json.dumps({**table,"chapter_index":True}).encode(),
                        json.dumps({**table,"rows":[["a","b","c"]]}).encode(),
                        json.dumps({**table,"rows":[["bad|native separator","b"]]}).encode()):
            with self.subTest(size=len(variant)),self.assertRaises(ValueError):
                self.read(variant)
        for invalid in ({"filename":"../path.json"},{"filename":"table.zip"},{"vertical":True},{"formats":["epub","mobi"]},
                        {"other_manifest":True},{"page_ornament":"segment"},{"llm":True}):
            with self.subTest(invalid=invalid),self.assertRaises(ValueError):
                self.read(raw,**invalid)
        tree=ast.parse((Path(__file__).resolve().parents[1]/"src/autobookforge/api/routes.py").read_text(encoding="utf-8"))
        upload=next(fn for fn in tree.body if isinstance(fn,ast.FunctionDef) and any(
            isinstance(d,ast.Call) and getattr(d.func,"attr",None)=="post" and d.args[0].value=="/upload"
            for d in fn.decorator_list))
        signature=ast.unparse(upload.args)
        self.assertIn("reference_table_file: Optional[UploadFile]=File(None)",signature)
        route=ast.unparse(upload)
        self.assertLess(route.index("read_uploaded_reference_table("),route.index("manager.submit(prepare)"))
        self.assertIn("table=table",route)
        self.assertIn("reference_table=table",route)

    def test_real_no_export_preflight_and_native_table_epub_worker(self):
        body,raw=self.fixture()
        table=self.read(raw)
        text=json.loads(raw)
        opts={"formats":["epub"],"title":"Synthetic field sheet","author":"Author","llm":False,"correct_level":0,
              "style":"registryfolio","indent_mode":"space","page_ornament":"chapter","vertical":False}
        original=text["rows"][0][1].encode("utf-8")
        with TemporaryDirectory() as tmp:
            root=Path(tmp)
            for input_bytes,wanted in [(body,True),(body.replace(original,b"changed"),False)]:
                with patch("autobookforge.api.authored_preflight.TemporaryDirectory",side_effect=lambda **kw: TemporaryDirectory(dir=root,**kw)):
                    preflight=preflight_authored_manuscript(BytesIO(input_bytes),"book.txt",opts,table=table)
                self.assertIs(preflight["ready"],wanted)
                self.assertEqual(list(root.iterdir()),[])
            source=root/"source.txt"
            source.write_bytes(body)
            manager=JobManager()
            job=manager.create("source.txt",str(source),{**opts,"output_dir":str(root/"export"),"cover":False,"font_embed":"none"},
                               reference_table=table)
            self.assertNotIn(table.caption,json.dumps(job.as_dict(),ensure_ascii=False))
            self.assertNotIn("reference_table",job.as_dict()["options"])
            manager._run(job)
            self.assertEqual(job.status,"done",job.error)
            with ZipFile(job.result["output_files"]["epub"]) as package:
                xml=ET.fromstring(package.read("EPUB/chap_0000.xhtml"))
            node=xml.find(".//{*}table[@class='abf-reference-table']")
            self.assertIsNotNone(node)
            self.assertEqual(node.findtext("{*}caption"),text["caption"])
            self.assertEqual(["".join(cell.itertext()) for cell in node.findall("{*}thead/{*}tr/{*}th")],text["header"])
            actual=[["".join(cell.itertext()) for cell in row] for row in node.findall("{*}tbody/{*}tr")]
            self.assertEqual(actual,text["rows"])
            self.assertTrue(all(cell.get("scope")=="row" for cell in node.findall("{*}tbody/{*}tr/{*}th")))
            self.assertEqual("".join(xml.itertext()).count(table.caption),1)
