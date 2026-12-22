import ast
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api.authored_chat_upload import read_uploaded_authored_chat
from autobookforge.api.authored_preflight import preflight_authored_manuscript
from autobookforge.api.jobs import JobManager
from autobookforge.core.authored_chat import CHAT_MANIFEST_BYTES


_ROOT=Path(__file__).resolve().parents[1]


def fixture():
    doc=(_ROOT/"docs/AUTHORED-CHAT.md").read_text(encoding="utf-8")
    fence=chr(96)*3
    return tuple(doc.split(fence+kind+"\n",1)[1].split("\n"+fence,1)[0].encode("utf-8") for kind in ("text","json"))


def upload(raw,filename="chat.json",**changes):
    opts={"formats":["epub"],"vertical":False,"llm":False,"page_ornament":"chapter","other_manifest":False}
    return read_uploaded_authored_chat(BytesIO(raw),filename,**{**opts,**changes})


class WebAuthoredChatTest(unittest.TestCase):
    def test_strict_native_fields_bounds_and_only_standalone(self):
        _,raw=fixture()
        model=json.loads(raw)
        self.assertEqual(len(upload(raw).turns),len(model["turns"]))
        invalid_turn=[{**model["turns"][0],"side":"middle"},*model["turns"][1:]]
        for payload in (b"",b"\xff",raw+b" "*CHAT_MANIFEST_BYTES,
                        b'{"chapter_index":0,"chapter_index":1,"turns":[]}',
                        json.dumps({**model,"source_path":"C:/private.txt"}).encode(),
                        json.dumps({**model,"turns":invalid_turn}).encode(),
                        json.dumps({**model,"chapter_index":True}).encode()):
            with self.assertRaises(ValueError):
                upload(payload)
        for invalid in ({"filename":"../chat.json"},{"formats":["epub","mobi"]},{"vertical":True},{"llm":True},
                        {"other_manifest":True},{"page_ornament":"segment"}):
            with self.assertRaises(ValueError):
                upload(raw,**invalid)
        body=ast.parse((_ROOT/"src/autobookforge/api/routes.py").read_text(encoding="utf-8")).body
        fn=next(node for node in body if isinstance(node,ast.FunctionDef) and any(
            isinstance(d,ast.Call) and getattr(d.func,"attr",None)=="post" and d.args[0].value=="/upload"
            for d in node.decorator_list))
        code=ast.unparse(fn)
        self.assertIn("authored_chat_file: Optional[UploadFile]=File(None)",code)
        self.assertLess(code.index("read_uploaded_authored_chat("),code.index("manager.submit(prepare)"))
        self.assertIn("authored_chat=chat",code)

    def test_exact_real_no_export_preflight_and_native_chapter_chat(self):
        body,raw=fixture()
        chat=upload(raw)
        opts={"formats":["epub"],"title":"Synthetic conversation","author":"Author","llm":False,"correct_level":0,
              "style":"taleschat","indent_mode":"space","page_ornament":"chapter","vertical":False}
        with TemporaryDirectory() as directory:
            root=Path(directory)
            for source,expected in ((body,True),(body.replace(chat.turns[0].message.encode(),b"Changed"),False)):
                with patch("autobookforge.api.authored_preflight.TemporaryDirectory",side_effect=lambda **kw: TemporaryDirectory(dir=root,**kw)):
                    result=preflight_authored_manuscript(BytesIO(source),"chapter.txt",opts,chat=chat)
                self.assertIs(result["ready"],expected)
                self.assertEqual(list(root.iterdir()),[])
            source=root/"chapter.txt"
            source.write_bytes(body)
            manager=JobManager()
            job=manager.create(source.name,str(source),{**opts,"output_dir":str(root/"out"),"cover":False,"font_embed":"none"},
                               authored_chat=chat)
            self.assertNotIn(chat.turns[0].message,json.dumps(job.as_dict(),ensure_ascii=False))
            manager._run(job)
            self.assertEqual(job.status,"done",job.error)
            with ZipFile(job.result["output_files"]["epub"]) as archive:
                doc=ET.fromstring(archive.read(f"EPUB/chap_{chat.chapter_index:04}.xhtml"))
            lists=doc.findall(".//{*}ol[@class='abf-chat']")
            self.assertEqual(len(lists),1)
            for node,turn in zip(lists[0],chat.turns,strict=True):
                self.assertEqual(node.get("class"),"abf-chat-"+turn.side)
                self.assertEqual(node.findtext(".//{*}strong"),turn.speaker)
                self.assertEqual(node.findtext(".//{*}p[@class='abf-chat-message']"),turn.message)
            self.assertEqual(source.read_bytes(),body)
