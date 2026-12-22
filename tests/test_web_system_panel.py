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
from autobookforge.api.system_panel_upload import read_uploaded_system_panel
from autobookforge.core.authored_system_panel import SYSTEM_PANEL_MANIFEST_BYTES


class WebSystemPanelTest(unittest.TestCase):
    def fixture(self):
        root=Path(__file__).resolve().parents[1]
        doc=(root/"docs/AUTHORED-SYSTEM-PANEL.md").read_text(encoding="utf-8")
        fence=chr(96)*3
        return tuple(doc.split(fence+kind+"\n",1)[1].split("\n"+fence,1)[0].encode("utf-8") for kind in ("text","json"))

    def read(self, raw, *, filename="panel.json", **changes):
        opts={"formats":["epub"],"vertical":False,"llm":False,"page_ornament":"chapter","other_manifest":False}
        return read_uploaded_system_panel(BytesIO(raw),filename,**{**opts,**changes})

    def test_adapter_matches_native_schema_without_path_or_combinations(self):
        _,raw=self.fixture()
        model=json.loads(raw)
        self.assertEqual(self.read(raw).rows,tuple(model["rows"]))
        for invalid in (b"",b"\xff", raw + b" "*SYSTEM_PANEL_MANIFEST_BYTES,
                        raw.replace(b'"chapter_index": 0',b'"chapter_index": 0, "chapter_index": 1'),
                        json.dumps({**model,"path":"C:/private.txt"}).encode(),
                        json.dumps({**model,"rows":["one\nsecond"]}).encode(),
                        json.dumps({**model,"chapter_index":True}).encode()):
            with self.subTest(size=len(invalid)),self.assertRaises(ValueError):
                self.read(invalid)
        for invalid in ({"formats":["epub","mobi"]},{"vertical":True},{"llm":True},{"page_ornament":"segment"},
                        {"other_manifest":True},{"filename":"../panel.json"}):
            with self.subTest(invalid=invalid),self.assertRaises(ValueError):
                self.read(raw,**invalid)
        route=Path(__file__).resolve().parents[1]/"src/autobookforge/api/routes.py"
        nodes=ast.parse(route.read_text(encoding="utf-8")).body
        upload=next(fn for fn in nodes if isinstance(fn,ast.FunctionDef) and any(
            isinstance(d,ast.Call) and getattr(d.func,"attr",None)=="post" and d.args[0].value=="/upload"
            for d in fn.decorator_list))
        body=ast.unparse(upload)
        self.assertLess(body.index("read_uploaded_system_panel("),body.index("manager.submit(prepare)"))
        self.assertIn("panel=panel",body)
        self.assertIn("authored_system_panel=panel",body)

    def test_no_export_raw_or_final_mismatch_and_real_worker_one_semantic_panel(self):
        body,raw=self.fixture()
        panel=self.read(raw)
        opts={"formats":["epub"],"title":"Synthetic field notes","author":"Author","llm":False,"correct_level":0,
              "style":"literary","indent_mode":"space","page_ornament":"chapter","vertical":False}
        stale=body.replace(panel.rows[0].encode(),b"changed",1)
        repeated=body+b"\n\n"+"\n\n".join((panel.title,*panel.rows)).encode()
        wrong_chapter=self.read(json.dumps({**json.loads(raw),"chapter_title":"Chapter that does not match"}).encode())
        with TemporaryDirectory() as tmp:
            root=Path(tmp)
            for source,spec,wanted in [(body,panel,True),(stale,panel,False),(repeated,panel,False),
                                       (body,wrong_chapter,False)]:
                with patch("autobookforge.api.authored_preflight.TemporaryDirectory",side_effect=lambda **kw: TemporaryDirectory(dir=root,**kw)):
                    report=preflight_authored_manuscript(BytesIO(source),"input.txt",opts,panel=spec)
                self.assertIs(report["ready"],wanted)
                self.assertEqual(list(root.iterdir()),[])
            source=root/"input.txt"
            source.write_bytes(body)
            manager=JobManager()
            job=manager.create("input.txt",str(source),{**opts,"output_dir":str(root/"out"),"cover":False,"font_embed":"none"},
                               authored_system_panel=panel)
            self.assertNotIn(panel.title,json.dumps(job.as_dict(),ensure_ascii=False))
            manager._run(job)
            self.assertEqual(job.status,"done",job.error)
            with ZipFile(job.result["output_files"]["epub"]) as archive:
                doc=ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                next_chapter=ET.fromstring(archive.read("EPUB/chap_0001.xhtml"))
            panels=doc.findall(".//{*}section[@class='abf-system-panel']")
            self.assertEqual(len(panels),1)
            self.assertIsNone(next_chapter.find(".//{*}section[@class='abf-system-panel']"))
            section=panels[0]
            self.assertEqual(section.findtext("{*}h2"),panel.title)
            self.assertEqual(section.get("aria-labelledby"),section.find("{*}h2").get("id"))
            self.assertEqual([p.text for p in section.findall("{*}div/{*}p")],list(panel.rows))
            self.assertEqual("".join(doc.itertext()).count(panel.title),1)
            self.assertIn("【系统】不是这段普通对话的标记", "".join(doc.itertext()))
