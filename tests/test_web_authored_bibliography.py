import ast
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api.authored_bibliography_upload import read_uploaded_authored_bibliography
from autobookforge.api.authored_preflight import preflight_authored_manuscript
from autobookforge.api.jobs import JobManager
from autobookforge.core.authored_bibliography import (
    BIBLIOGRAPHY_MAX_BYTES, prepare_bibliography, validate_bibliography_source,
)
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


ROOT=Path(__file__).resolve().parents[1]
THE_PARAGRAPH="Visible prose <before> and [R1] after."
OTHER="Unselected lookalike [R1]."
BODY=("\n\n".join(("第一章 河岸观察",THE_PARAGRAPH,OTHER,"第二章 复核记录","This last chapter has no marked citations."))).encode()
PLAN={"schema":"autobookforge.authored-bibliography.v1","entries":[
    {"marker":"[R1]","reference":"Record & trace <source note>.","citations":[
        {"chapter_index":0,"paragraph":THE_PARAGRAPH},
    ]},
]}


def pick(data=PLAN, filename="references.json", **changes):
    opts={"formats":["epub"],"llm":False,"vertical":False,"page_ornament":"chapter","other_manifest":False}
    raw=data if isinstance(data,bytes) else json.dumps(data).encode()
    return read_uploaded_authored_bibliography(BytesIO(raw),filename,**{**opts,**changes})


class WebAuthoredBibliographyTest(unittest.TestCase):
    def test_strict_bounded_author_only_data_and_pre_admission_route(self):
        self.assertEqual(pick().entries[0].reference,PLAN["entries"][0]["reference"])
        for bad in (b"",b"\xff",b'{"schema":"x","schema":"y"}',b" "*(BIBLIOGRAPHY_MAX_BYTES+1),
                    {**PLAN,"private_path":"PRIVATE VALUE"}):
            with self.assertRaises(ValueError) as error:
                pick(bad)
            self.assertNotIn("PRIVATE VALUE",str(error.exception))
        padded=json.dumps(PLAN).encode()+b" "*(30*1024)
        self.assertEqual(pick(padded),pick())
        for bad in ({"filename":"../references.json"},{"formats":["epub","mobi"]},{"vertical":True},{"llm":True},
                    {"page_ornament":"segment"},{"other_manifest":True}):
            with self.assertRaises(ValueError):
                pick(**bad)
        tree=ast.parse((ROOT/"src/autobookforge/api/routes.py").read_text(encoding="utf-8"))
        route=next(node for node in tree.body if isinstance(node,ast.FunctionDef) and any(
            isinstance(d,ast.Call) and getattr(d.func,"attr","")=="post" and d.args[0].value=="/upload"
            for d in node.decorator_list))
        code=ast.unparse(route)
        self.assertLess(code.index("read_uploaded_authored_bibliography("),code.index("manager.submit(prepare)"))
        self.assertIn("public_history_file",code[code.index("bibliography = read_uploaded_authored_bibliography("):
                                                 code.index("if authored_epigraph_file is not None:")])
        self.assertIn("authored_bibliography=bibliography",code)

    def test_actual_native_dry_run_checks_raw_and_final_and_worker_round_trip(self):
        bibliography = pick()
        bad_chapter=pick({**PLAN,"entries":[{**PLAN["entries"][0],"citations":[
            {"chapter_index":1,"paragraph":THE_PARAGRAPH},
        ]}]})
        opts={"formats":["epub"],"title":"Synthetic bibliography","author":"Author","llm":False,
              "correct_level":0,"style":"referencefolio","indent_mode":"space","page_ornament":"chapter","vertical":False}
        with TemporaryDirectory() as directory:
            root=Path(directory)
            source=root/"study.txt"
            source.write_bytes(BODY)
            blocked_out=root/"never-created"
            pipe=AutoBookPipeline(cache_dir=str(root/"cache"))
            with (patch("autobookforge.pipeline.orchestrator.validate_bibliography_source",
                        wraps=validate_bibliography_source) as raw_check,
                  patch("autobookforge.pipeline.orchestrator.prepare_bibliography",
                        wraps=prepare_bibliography) as final_check):
                first=pipe.run(str(source),PipelineOptions(output_dir=str(blocked_out),cover=True,
                    dry_run=True,use_cache=False,correct_level=0,authored_bibliography=bibliography))
                self.assertTrue(first.success,first.message)
                raw_check.assert_called_once()
                final_check.assert_called_once()
            self.assertFalse(blocked_out.exists())
            self.assertEqual(first.output_files,{})
            with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                       side_effect=lambda **kw: TemporaryDirectory(dir=root,**kw)):
                for manuscript,selection,ready in ((BODY,bibliography,True),
                        (BODY.replace(THE_PARAGRAPH.encode(),b"Changed paragraph."),bibliography,False),
                        (BODY,bad_chapter,False)):
                    result=preflight_authored_manuscript(BytesIO(manuscript),"study.txt",opts,bibliography=selection)
                    self.assertIs(result["ready"],ready)
                    self.assertNotIn(PLAN["entries"][0]["reference"],json.dumps(result))
            self.assertFalse(list(root.glob("abf-authored-check-*")))
            manager=JobManager()
            job=manager.create(source.name,str(source),{**opts,"output_dir":str(root/"out"),
                               "cover":False,"font_embed":"none"},authored_bibliography=bibliography)
            self.assertNotIn(PLAN["entries"][0]["reference"],json.dumps(job.as_dict()))
            manager._run(job)
            self.assertEqual(job.status,"done",job.error)
            self.assertIsNone(job._authored_bibliography)
            with ZipFile(job.result["output_files"]["epub"]) as epub:
                self.assertIn(b".abf-bibliography-entry > p > .abf-bibliography-marker { grid-column: 1; }",
                              epub.read("EPUB/style/main.css"))
                chapter=ET.fromstring(epub.read("EPUB/chap_0000.xhtml"))
                leaf=ET.fromstring(epub.read("EPUB/abf-bibliography.xhtml"))
                nav=ET.fromstring(epub.read("EPUB/nav.xhtml"))
            self.assertEqual([a.get("href") for a in nav.findall(".//{*}a")].count("abf-bibliography.xhtml"),1)
            cited=chapter.find(".//{*}a[@role='doc-biblioref']")
            self.assertEqual(cited.text,"[R1]")
            citation_id=cited.get("href").split("#",1)[1]
            reference=leaf.find(f".//{{*}}li[@id='{citation_id}']")
            self.assertIn(PLAN["entries"][0]["reference"],"".join(reference.itertext()))
            self.assertEqual(reference.find(".//{*}a").get("href"),"chap_0000.xhtml#"+cited.get("id"))
            ordinary=next(p for p in chapter.findall(".//{*}p") if p.text==OTHER)
            self.assertIsNone(ordinary.find("{*}a"))
            self.assertEqual(source.read_bytes(),BODY)
