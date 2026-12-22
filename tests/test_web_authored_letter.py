import ast
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api.authored_letter_upload import WEB_LETTER_LIMIT, read_uploaded_authored_letter
from autobookforge.api.authored_preflight import preflight_authored_manuscript
from autobookforge.api.jobs import JobManager


ROOT=Path(__file__).resolve().parents[1]


def fixture():
    guide=(ROOT/"docs/AUTHORED-LETTER.md").read_text(encoding="utf-8")
    fence=chr(96)*3
    return tuple(guide.split(fence+kind+"\n",1)[1].split("\n"+fence,1)[0].encode()
                 for kind in ("text","json"))


def pick(raw, filename="letter.json", **changes):
    opts={"formats":["epub"],"llm":False,"vertical":False,"page_ornament":"chapter","other_manifest":False}
    return read_uploaded_authored_letter(BytesIO(raw),filename,**{**opts,**changes})


class WebAuthoredLetterTest(unittest.TestCase):
    def test_bounded_existing_parser_no_private_error_and_pre_admission_route(self):
        _,raw=fixture()
        data=json.loads(raw)
        self.assertEqual(pick(raw).signoff,data["signoff"])
        for invalid in (b"",b"\xff",b'{"date":"x","date":"y"}',raw+b" "*WEB_LETTER_LIMIT,
                        json.dumps({**data,"hidden":"PRIVATE VALUE"}).encode(),
                        json.dumps({**data,"paragraphs":[]}).encode(),json.dumps({**data,"chapter_index":True}).encode()):
            with self.assertRaises(ValueError) as held:
                pick(invalid)
            self.assertNotIn("PRIVATE VALUE",str(held.exception))
        for invalid in ({"filename":"../letter.json"},{"formats":["mobi"]},{"llm":True},{"vertical":True},
                        {"page_ornament":"segment"},{"other_manifest":True}):
            with self.assertRaises(ValueError):
                pick(raw,**invalid)
        tree=ast.parse((ROOT/"src/autobookforge/api/routes.py").read_text(encoding="utf-8"))
        route=next(node for node in tree.body if isinstance(node,ast.FunctionDef) and any(
            isinstance(d,ast.Call) and getattr(d.func,"attr","")=="post" and d.args[0].value=="/upload"
            for d in node.decorator_list))
        code=ast.unparse(route)
        self.assertLess(code.index("read_uploaded_authored_letter("),code.index("manager.submit(prepare)"))
        self.assertIn("authored_letter=letter",code)

    def test_actual_dry_run_exact_unique_letter_and_typed_worker_epub(self):
        body,raw=fixture()
        letter=pick(raw)
        opts={"formats":["epub"],"title":"Synthetic letter","author":"Author","llm":False,
              "correct_level":0,"style":"letterdesk","indent_mode":"space","page_ornament":"chapter","vertical":False}
        rows=[letter.date,letter.salutation,*letter.paragraphs,letter.signoff]
        duplicate=body+b"\n\n"+"\n\n".join(rows).encode()
        with TemporaryDirectory() as directory:
            root=Path(directory)
            with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                       side_effect=lambda **kw: TemporaryDirectory(dir=root,**kw)):
                cases = [(body,True),(duplicate,False)]
                cases.extend((body.replace(field.encode(),b"Changed."),False) for field in rows)
                for manuscript,ready in cases:
                    result=preflight_authored_manuscript(BytesIO(manuscript),"letter.txt",opts,letter=letter)
                    self.assertIs(result["ready"],ready)
                    self.assertEqual(result.get("checked_letter_body_paragraphs"),len(letter.paragraphs) if ready else None)
                    for row in rows:
                        self.assertNotIn(row,json.dumps(result,ensure_ascii=False))
            self.assertEqual(list(root.iterdir()),[])
            source=root/"letter.txt"
            source.write_bytes(body)
            markers = {"letterdesk": b"grid-template-columns: minmax(5em, 1fr) minmax(0, 4fr);",
                       "correspondencedocket": b".abf-letter-body:has(> p:nth-child(3))"}
            documents = []
            for style, marker in markers.items():
                manager=JobManager()
                job=manager.create(source.name,str(source),{**opts,"style":style,"output_dir":str(root/style),
                                   "cover":False,"font_embed":"none"},authored_letter=letter)
                self.assertNotIn(letter.signoff,json.dumps(job.as_dict(),ensure_ascii=False))
                manager._run(job)
                self.assertEqual(job.status,"done",job.error)
                self.assertIsNone(job._authored_letter)
                with ZipFile(job.result["output_files"]["epub"]) as artifact:
                    documents.append(artifact.read("EPUB/chap_0000.xhtml"))
                    self.assertIn(marker,artifact.read("EPUB/style/main.css"))
                doc=ET.fromstring(documents[-1])
                node=doc.find(".//{*}section[@class='abf-letter']")
                self.assertEqual([p.text for p in node.findall(".//{*}p")],rows)
            self.assertEqual(documents[0],documents[1])
            self.assertEqual(source.read_bytes(),body)
