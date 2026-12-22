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
from autobookforge.api.composition_upload import (
    bind_composition_source, issue_composition_approval, matches_composition_approval, read_uploaded_composition,
)
from autobookforge.api.jobs import JobManager


def encoded(obj):
    return json.dumps(obj,ensure_ascii=False).encode("utf-8")


class WebCompositionTest(unittest.TestCase):
    def fixture(self, version):
        first,second="第一章 浮桥","第二章 山原"
        quote, attribution="河边石阶依然清楚。","公共笔记 · 试稿"
        lines=["纸鸢向北。","晚风过桥。"]
        prose="它缓缓走到旧桥的东端，路过那家在山坡上亮着灯的店。"+"那天黄昏河水很平，孩子们一直坐到天色暗下来。"
        first_rows=[first,quote,attribution,prose]
        second_rows=[second,prose+"回家的路已经没有车。"]
        (second_rows if version==1 else first_rows).extend(lines)
        body="\n\n".join(first_rows+second_rows).encode("utf-8")
        plan={"schema":f"autobookforge.authored-composition.v{version}","placements":[
            {"kind":"epigraph","chapter_title":first,"selection":"quote.json"},
            {"kind":"verse","chapter_title":second if version==1 else first,"selection":"verse.json"}
        ]}
        children=[("quote.json",encoded({"chapter_index":0,"quote":quote,"attribution":attribution})),
                   ("verse.json",encoded({"chapter_index":1 if version==1 else 0,"stanzas":[lines]}))]
        return body,plan,children

    def pick(self, plan, children, **changes):
        opts=dict(formats=["epub"],vertical=False,llm=False,page_ornament="chapter",other_manifest=False)
        raw=encoded(plan) if isinstance(plan,dict) else plan
        return read_uploaded_composition(("plan.json",BytesIO(raw)),[(n,BytesIO(d)) for n,d in children],**{**opts,**changes})

    def test_rejects_extra_case_aliased_paths_and_strict_budgets(self):
        _,plan,children=self.fixture(1)
        first,second=children
        for manifest,selected in [
            (plan,[first]),(plan,[first,second,("extra.json",b"{}")]),
            (plan,[first,("QUOTE.json",second[1])]),(plan,[first,("Verse.json",second[1])]),
            (plan,[("plan.json",first[1]),second]),(plan,[("../quote.json",first[1]),second]),
            ({**plan,"placements":[{**plan["placements"][0],"selection":"../quote.json"},plan["placements"][1]]},children),
            (encoded(plan)+b" "*(12*1024),children),(plan,[first,("verse.json",second[1]+b" "*(192*1024))]),
            (plan,[first,("verse.json",second[1]+b" "*(20*1024))]),
            (b'{"schema":"a","schema":"b","placements":[]}',children),
        ]:
            with self.subTest(names=[pair[0] for pair in selected]),self.assertRaises(ValueError):
                self.pick(manifest,selected)
        for invalid in ({"other_manifest":True},{"vertical":True},{"llm":True},{"page_ornament":"segment"},{"formats":["epub","mobi"]}):
            with self.assertRaises(ValueError):
                self.pick(plan,children,**invalid)
        route=Path(__file__).resolve().parents[1]/"src/autobookforge/api/routes.py"
        tree=ast.parse(route.read_text(encoding="utf-8"))
        fn=next(node for node in tree.body if isinstance(node,ast.FunctionDef) and any(
            isinstance(d,ast.Call) and getattr(d.func,"attr",None)=="post" and d.args[0].value=="/upload"
            for d in node.decorator_list))
        code=ast.unparse(fn)
        self.assertLess(code.index("matches_composition_approval("),code.index("manager.submit(prepare)"))
        self.assertIn("if composition_input_digest is not None and result['ready']:",code)
        self.assertIn("authored_composition=composition",code)
        self.assertIn("stage_uploaded_manuscript(UPLOAD_DIR, OUTPUT_DIR, safe_name, source_stream)",code)

    def test_real_v1_v2_native_dry_runs_and_worker_exports_exact_structures(self):
        opts={"formats":["epub"],"title":"Synthetic study","author":"Reviewer","llm":False,"correct_level":0,
              "style":"literary","indent_mode":"space","page_ornament":"chapter","vertical":False}
        with TemporaryDirectory() as tmp:
            root=Path(tmp)
            for version in (1,2):
                body,plan,children=self.fixture(version)
                with patch("autobookforge.api.composition_upload.TemporaryDirectory",
                           side_effect=lambda **kw: TemporaryDirectory(dir=root,**kw)):
                    upload=self.pick(plan,children)
                self.assertFalse(list(root.glob("abf-web-composition-*")))
                approved,exact=bind_composition_source(BytesIO(body),"book.txt",upload,opts)
                self.assertEqual(approved,body)
                with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                           side_effect=lambda **kw: TemporaryDirectory(dir=root,**kw)):
                    yes=preflight_authored_manuscript(BytesIO(approved),"book.txt",opts,composition=upload.selection)
                    stale=preflight_authored_manuscript(BytesIO(body.replace("纸鸢向北".encode(),b"stale")),
                                                       "book.txt",opts,composition=upload.selection)
                self.assertTrue(yes["ready"])
                self.assertFalse(stale["ready"])
                self.assertFalse(list(root.glob("abf-authored-check-*")))
                self.assertFalse(matches_composition_approval(True,exact,exact))
                token=issue_composition_approval(exact)
                self.assertFalse(matches_composition_approval(False,token,exact))
                self.assertTrue(matches_composition_approval(True,token,exact))
                _,changed_source=bind_composition_source(BytesIO(body+b"\n"),"book.txt",upload,opts)
                _,changed_style=bind_composition_source(BytesIO(body),"book.txt",upload,{**opts,"style":"minimal"})
                changed_child=self.pick(plan,[children[0],(children[1][0],children[1][1]+b" ")])
                _,changed_bag=bind_composition_source(BytesIO(body),"book.txt",changed_child,opts)
                for changed in (changed_source,changed_style,changed_bag):
                    self.assertFalse(matches_composition_approval(True,token,changed))
                source=root/f"book{version}.txt"
                source.write_bytes(approved)
                manager=JobManager()
                job=manager.create(source.name,str(source),{**opts,"output_dir":str(root/f"v{version}"),
                    "cover":False,"font_embed":"none"},authored_composition=upload.selection)
                self.assertNotIn("河边石阶",json.dumps(job.as_dict(),ensure_ascii=False))
                manager._run(job)
                self.assertEqual(job.status,"done",job.error)
                with ZipFile(job.result["output_files"]["epub"]) as artifact:
                    first=ET.fromstring(artifact.read("EPUB/chap_0000.xhtml"))
                    selected=ET.fromstring(artifact.read(f"EPUB/chap_{1 if version==1 else 0:04}.xhtml"))
                    self.assertIsNotNone(first.find(".//{*}figure[@class='chapter-epigraph']"))
                    self.assertIsNotNone(selected.find(".//{*}p[@class='verse-stanza']"))
                self.assertEqual(source.read_bytes(),body)

    def test_native_system_panel_is_allowed_as_own_chapter_not_same_chapter_pair(self):
        body,plan,children=self.fixture(2)
        chapter="第三章 夜明"
        panel={"chapter_index":2,"chapter_title":chapter,"title":"【系统】行程状态","rows":["渡口开放。","下一站由作者填写。"]}
        grown=body + ("\n\n"+ "\n\n".join((chapter,"这是普通对白，不是提示。",panel["title"],*panel["rows"],
                   "这一章末尾仍然是原来的正文。"))).encode("utf-8")
        selection={"kind":"system-panel","selection":"panel.json","chapter_title":chapter}
        plan["placements"].append(selection)
        children.append(("panel.json",encoded(panel)))
        uploaded=self.pick(plan,children)
        opts={"formats":["epub"],"title":"Synthetic composition with panel","author":"Author","llm":False,
              "correct_level":0,"style":"lightserial","indent_mode":"space","page_ornament":"chapter","vertical":False}
        with TemporaryDirectory() as tmp:
            root=Path(tmp)
            with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                       side_effect=lambda **kw: TemporaryDirectory(dir=root,**kw)):
                self.assertTrue(preflight_authored_manuscript(BytesIO(grown),"book.txt",opts,
                    composition=uploaded.selection)["ready"])
            source=root/"source.txt"
            source.write_bytes(grown)
            manager=JobManager()
            job=manager.create(source.name,str(source),{**opts,"output_dir":str(root/"out"),
                "cover":False,"font_embed":"none"},authored_composition=uploaded.selection)
            manager._run(job)
            self.assertEqual(job.status,"done",job.error)
            with ZipFile(job.result["output_files"]["epub"]) as archive:
                first=ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                third=ET.fromstring(archive.read("EPUB/chap_0002.xhtml"))
            self.assertIsNone(first.find(".//{*}section[@class='abf-system-panel']"))
            native=third.find(".//{*}section[@class='abf-system-panel']")
            self.assertEqual(native.findtext("{*}h2"),panel["title"])
            self.assertEqual([p.text for p in native.findall("{*}div/{*}p")],panel["rows"])

        initial=plan["placements"][1]["chapter_title"]
        contender={**selection,"chapter_title":initial}
        parsed_panel=encoded({**panel,"chapter_title":initial,"chapter_index":0})
        bad={**plan,"placements":[plan["placements"][1],contender]}
        with self.assertRaises(ValueError):
            self.pick(bad,[children[1],("panel.json",parsed_panel)])
