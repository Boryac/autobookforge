import ast
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api.authored_epigraph_upload import read_uploaded_authored_epigraph
from autobookforge.core.authored_epigraph import EPIGRAPH_MANIFEST_BYTES
from autobookforge.api.authored_preflight import preflight_authored_manuscript
from autobookforge.api.jobs import JobManager


ROOT=Path(__file__).resolve().parents[1]


def fixture():
    guide=(ROOT/"docs/AUTHORED-EPIGRAPH.md").read_text(encoding="utf-8")
    fence=chr(96)*3
    return tuple(guide.split(fence+kind+"\n",1)[1].split("\n"+fence,1)[0].encode()
                 for kind in ("text","json"))


def pick(raw, filename="epigraph.json", **changes):
    opts={"formats":["epub"],"llm":False,"vertical":False,"page_ornament":"chapter","other_manifest":False}
    return read_uploaded_authored_epigraph(BytesIO(raw),filename,**{**opts,**changes})


class WebAuthoredEpigraphTest(unittest.TestCase):
    def test_bounded_existing_parser_no_private_error_and_pre_admission_route(self):
        _,raw=fixture()
        data=json.loads(raw)
        self.assertEqual(pick(raw).attribution,data["attribution"])
        for invalid in (b"",b"\xff",b'{"date":"x","date":"y"}',raw+b" "*EPIGRAPH_MANIFEST_BYTES,
                        json.dumps({**data,"hidden":"PRIVATE VALUE"}).encode(),
                        json.dumps({**data,"quote":data["attribution"]}).encode(),json.dumps({**data,"chapter_index":True}).encode()):
            with self.assertRaises(ValueError) as held:
                pick(invalid)
            self.assertNotIn("PRIVATE VALUE",str(held.exception))
        for invalid in ({"filename":"../epigraph.json"},{"formats":["mobi"]},{"llm":True},{"vertical":True},
                        {"page_ornament":"segment"},{"other_manifest":True}):
            with self.assertRaises(ValueError):
                pick(raw,**invalid)
        tree=ast.parse((ROOT/"src/autobookforge/api/routes.py").read_text(encoding="utf-8"))
        route=next(node for node in tree.body if isinstance(node,ast.FunctionDef) and any(
            isinstance(d,ast.Call) and getattr(d.func,"attr","")=="post" and d.args[0].value=="/upload"
            for d in node.decorator_list))
        code=ast.unparse(route)
        self.assertLess(code.index("read_uploaded_authored_epigraph("),code.index("manager.submit(prepare)"))
        self.assertIn("authored_epigraph=epigraph",code)


    def test_real_no_export_preflight_and_native_unique_opening_semantics(self):
        body,raw=fixture()
        epigraph=pick(raw)
        quote=epigraph.quote.encode()
        opening=(epigraph.quote+"\n\n"+epigraph.attribution).encode()
        opts={"formats":["epub"],"title":"Synthetic epigraph","author":"Author","llm":False,
              "correct_level":0,"style":"thresholdfolio","indent_mode":"space","page_ornament":"chapter","vertical":False}
        with TemporaryDirectory() as directory:
            root=Path(directory)
            with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                       side_effect=lambda **kw: TemporaryDirectory(dir=root,**kw)):
                for manuscript,ready in ((body,True),(body.replace(quote,b"Changed quote."),False),
                                         (b"Earlier prose.\n\n"+body,False),(opening,False),
                                         (body+b"\n\n"+opening,False)):
                    result=preflight_authored_manuscript(BytesIO(manuscript),"chapter.txt",opts,epigraph=epigraph)
                    self.assertIs(result["ready"],ready)
                    self.assertNotIn(epigraph.attribution,json.dumps(result,ensure_ascii=False))
            self.assertEqual(list(root.iterdir()),[])
            source=root/"chapter.txt"
            source.write_bytes(body)
            manager=JobManager()
            job=manager.create(source.name,str(source),{**opts,"output_dir":str(root/"out"),
                               "cover":False,"font_embed":"none"},authored_epigraph=epigraph)
            self.assertNotIn(epigraph.attribution,json.dumps(job.as_dict(),ensure_ascii=False))
            manager._run(job)
            self.assertEqual(job.status,"done",job.error)
            self.assertIsNone(job._authored_epigraph)
            with ZipFile(job.result["output_files"]["epub"]) as artifact:
                doc=ET.fromstring(artifact.read("EPUB/chap_0000.xhtml"))
                self.assertIn(b".chapter-epigraph:first-child:has(+ p)",artifact.read("EPUB/style/main.css"))
            opening_node,*body_nodes=list(doc.find(".//{*}div[@class='chapter-body']"))
            self.assertEqual(opening_node.findtext("{*}blockquote/{*}p"),epigraph.quote)
            self.assertEqual(opening_node.findtext("{*}figcaption"),epigraph.attribution)
            self.assertTrue(body_nodes[0].tag.endswith("}p"))
            self.assertEqual(source.read_bytes(),body)
