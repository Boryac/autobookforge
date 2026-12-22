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
                opts={**opts,'style':'thresholdfolio' if version==2 else 'literary'}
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
                    if version == 2:
                        css=artifact.read("EPUB/style/main.css")
                        self.assertIn(b".chapter-epigraph:first-child:has(+ p)",css)
                        chapter_body=list(first.find(".//{*}div[@class='chapter-body']"))
                        self.assertEqual(chapter_body[0].get("class"),"chapter-epigraph")
                        self.assertTrue(chapter_body[1].tag.endswith("}p"))
                        data=json.loads(children[0][1])
                        self.assertEqual(chapter_body[0].findtext("{*}blockquote/{*}p"),data["quote"])
                        self.assertEqual(chapter_body[0].findtext("{*}figcaption"),data["attribution"])
                        self.assertEqual([span.text for span in selected.findall(".//{*}p[@class='verse-stanza']/{*}span")],
                                         json.loads(children[1][1])["stanzas"][0])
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

    def test_interviewdesk_reviewed_exact_composition_and_actual_question_answer_semantics(self):
        body, plan, children = self.fixture(1)
        chapter = "第三章 访谈"
        interview = {"chapter_index": 2, "exchanges": [
            {"question": "第一次是在哪儿记录的？", "answer": ["在旧桥下面。", "第二段记录了水位。"]},
            {"question": "后来怎么确认？", "answer": ["对照了第二份笔记。"]},
        ]}
        rows = [line for exchange in interview["exchanges"] for line in (exchange["question"], *exchange["answer"])]
        body += ("\n\n" + "\n\n".join([chapter, "访谈按原样记录。", *rows, "问答结束。"])).encode()
        plan["placements"].append({"kind": "interview", "chapter_title": chapter, "selection": "interview.json"})
        children.append(("interview.json", encoded(interview)))
        upload = self.pick(plan, children)
        v2 = self.pick({**plan,"schema":"autobookforge.authored-composition.v2"}, children)
        opts = {"formats":["epub"], "title":"Synthetic", "author":"Author", "llm":False,
                "correct_level":0, "style":"interviewdesk", "indent_mode":"space",
                "page_ornament":"chapter", "vertical":False}
        approved, pin = bind_composition_source(BytesIO(body), "book.txt", upload, opts)
        changed = body.replace(rows[0].encode(), b"Different question.")
        _, changed_pin = bind_composition_source(BytesIO(changed), "book.txt", upload, opts)
        with TemporaryDirectory() as directory:
            root = Path(directory)
            with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                       side_effect=lambda **kw: TemporaryDirectory(dir=root, **kw)):
                for selection in (upload.selection, v2.selection):
                    self.assertTrue(preflight_authored_manuscript(BytesIO(approved), "book.txt", opts,
                        composition=selection)["ready"])
                self.assertFalse(preflight_authored_manuscript(BytesIO(changed), "book.txt", opts,
                    composition=upload.selection)["ready"])
            self.assertEqual(list(root.iterdir()), [])
            token = issue_composition_approval(pin)
            self.assertTrue(matches_composition_approval(True, token, pin))
            self.assertFalse(matches_composition_approval(True, token, changed_pin))
            source = root / "book.txt"
            source.write_bytes(approved)
            manager = JobManager()
            job = manager.create(source.name, str(source), {**opts, "output_dir":str(root / "out"),
                                 "cover":False,"font_embed":"none"}, authored_composition=upload.selection)
            manager._run(job)
            self.assertEqual(job.status, "done", job.error)
            with ZipFile(job.result["output_files"]["epub"]) as epub:
                doc = ET.fromstring(epub.read("EPUB/chap_0002.xhtml"))
                self.assertIn(b"Interview Desk", epub.read("EPUB/style/main.css"))
            terms = list(doc.find(".//{*}section[@class='abf-interview']/{*}dl"))
            self.assertEqual([term.tag.rsplit("}",1)[-1] for term in terms], ["dt", "dd"] * 2)
            self.assertEqual([(q.text,[p.text for p in a]) for q,a in zip(terms[::2],terms[1::2],strict=True)],
                             [(row["question"],row["answer"]) for row in interview["exchanges"]])

    def test_workbenchfolio_v2_technical_pair_exact_review_and_native_epub_order(self):
        chapter = "第一章 核对账目"
        task = {"chapter_index":0,"title":"核对两份清单","preparation":["准备现有资料。"],
                "steps":["先查看标题。","再核对表格。"],"verification":"最后复查两处编号。"}
        table = {"chapter_index":0,"caption":"编号查询","header":["记录","编号"],
                 "rows":[["初版","甲一"],["再版","乙二"]]}
        rows=[chapter,"先了解本次工作。",task["title"],*task["preparation"],*task["steps"],task["verification"],
              table["caption"],*[" | ".join(row) for row in [table["header"],*table["rows"]]],
              "核对完毕。","第二章 后续复查","下一次复核应使用另一册资料。"]
        body="\n\n".join(rows).encode()
        plan={"schema":"autobookforge.authored-composition.v2","placements":[
            {"kind":"procedure","chapter_title":chapter,"selection":"procedure.json"},
            {"kind":"reference-table","chapter_title":chapter,"selection":"table.json"},
        ]}
        children=[("procedure.json",encoded(task)),("table.json",encoded(table))]
        with self.assertRaises(ValueError):
            self.pick({**plan,"schema":"autobookforge.authored-composition.v1"},children)
        selection=self.pick(plan,children)
        opts={"formats":["epub"],"title":"Workbench","author":"Author","llm":False,"correct_level":0,
              "style":"workbenchfolio","indent_mode":"space","page_ornament":"chapter","vertical":False}
        source_bytes,pin=bind_composition_source(BytesIO(body),"manual.txt",selection,opts)
        stale=body.replace(task["steps"][0].encode(),b"Changed step.")
        _,old_pin=bind_composition_source(BytesIO(stale),"manual.txt",selection,opts)
        with TemporaryDirectory() as directory:
            root=Path(directory)
            with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                       side_effect=lambda **kw: TemporaryDirectory(dir=root,**kw)):
                self.assertTrue(preflight_authored_manuscript(BytesIO(source_bytes),"manual.txt",opts,
                    composition=selection.selection)["ready"])
                self.assertFalse(preflight_authored_manuscript(BytesIO(stale),"manual.txt",opts,
                    composition=selection.selection)["ready"])
            self.assertEqual(list(root.iterdir()),[])
            approval=issue_composition_approval(pin)
            self.assertTrue(matches_composition_approval(True,approval,pin))
            self.assertFalse(matches_composition_approval(True,approval,old_pin))
            src=root/"manual.txt"
            src.write_bytes(source_bytes)
            manager=JobManager()
            job=manager.create(src.name,str(src),{**opts,"output_dir":str(root/"out"),"cover":False,"font_embed":"none"},
                               authored_composition=selection.selection)
            manager._run(job)
            self.assertEqual(job.status,"done",job.error)
            with ZipFile(job.result["output_files"]["epub"]) as epub:
                self.assertIn(b"grid-template-columns: minmax(0, 1.42fr) minmax(0, 1fr);",epub.read("EPUB/style/main.css"))
                doc=ET.fromstring(epub.read("EPUB/chap_0000.xhtml"))
            start,procedure,lookup,end=list(doc.find(".//{*}div[@class='chapter-body']"))
            self.assertEqual((start.text,end.text),(rows[1],rows[-3]))
            self.assertEqual([node.text for node in procedure.findall(".//{*}ol/{*}li")],task["steps"])
            self.assertEqual(lookup.findtext("{*}caption"),table["caption"])
            self.assertEqual([h.get("scope") for h in lookup.findall(".//{*}th")],["col","col","row","row"])
            self.assertEqual(src.read_bytes(),body)

    def test_transcriptfolio_v2_retains_exact_chat_and_sidenote_after_explicit_approval(self):
        title="Chapter 1 Archive"
        chat={"chapter_index":0,"turns":[
            {"speaker":"Archivist","message":"Read the old record.","side":"left"},
            {"speaker":"Reader","message":"The margin has a mark.","side":"right"},
        ]}
        side={"chapter_index":0,"paragraph":"Note this source paragraph.","note":"A private editorial clause."}
        rows=[field for turn in chat["turns"] for field in (turn["speaker"],turn["message"])]
        source_text="\n\n".join((title,"A separate introduction.",*rows,side["paragraph"],side["note"],
                                 "Chapter 2 Afterward","A separate ending.")).encode()
        plan={"schema":"autobookforge.authored-composition.v2","placements":[
            {"kind":"chat","chapter_title":title,"selection":"chat.json"},
            {"kind":"sidenote","chapter_title":title,"selection":"note.json"},
        ]}
        children=[("chat.json",encoded(chat)),("note.json",encoded(side))]
        opts={"formats":["epub"],"title":"Transcript proof","author":"Author","llm":False,
              "correct_level":0,"style":"transcriptfolio","indent_mode":"space",
              "page_ornament":"chapter","vertical":False}
        with self.assertRaises(ValueError):
            self.pick({**plan,"schema":"autobookforge.authored-composition.v1"},children)
        with self.assertRaises(ValueError):
            self.pick(plan,children[:1])
        upload=self.pick(plan,children)
        approved,pin=bind_composition_source(BytesIO(source_text),"archive.txt",upload,opts)
        with TemporaryDirectory() as directory:
            root=Path(directory)
            with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                       side_effect=lambda **kw: TemporaryDirectory(dir=root,**kw)):
                yes=preflight_authored_manuscript(BytesIO(approved),"archive.txt",opts,composition=upload.selection)
                self.assertTrue(yes["ready"],yes)
                self.assertNotIn(side["note"],json.dumps(yes))
                for old in (rows[1], side["note"]):
                    stale=approved.replace(old.encode(),b"Changed source field.")
                    self.assertFalse(preflight_authored_manuscript(
                        BytesIO(stale),"archive.txt",opts,composition=upload.selection)["ready"])
                overlap=self.pick(plan,[children[0],("note.json",encoded({
                    **side,"paragraph":rows[-1],"note":side["paragraph"]}))])
                self.assertFalse(preflight_authored_manuscript(
                    BytesIO(approved),"archive.txt",opts,composition=overlap.selection)["ready"])
            self.assertEqual(list(root.iterdir()),[])
            token=issue_composition_approval(pin)
            self.assertFalse(matches_composition_approval(False,token,pin))
            self.assertTrue(matches_composition_approval(True,token,pin))
            updated=self.pick(plan,[children[0],("note.json",children[1][1]+b" ")])
            _,new_pin=bind_composition_source(BytesIO(source_text),"archive.txt",updated,opts)
            self.assertFalse(matches_composition_approval(True,token,new_pin))
            source=root/"archive.txt"; source.write_bytes(approved)
            manager=JobManager()
            job=manager.create(source.name,str(source),{**opts,"output_dir":str(root/"out"),
                "cover":False,"font_embed":"none"},authored_composition=upload.selection)
            self.assertNotIn(side["note"],json.dumps(job.as_dict()))
            manager._run(job)
            self.assertEqual(job.status,"done",job.error)
            self.assertIsNone(job._authored_composition)
            with ZipFile(job.result["output_files"]["epub"]) as archive:
                doc=ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                self.assertIn(b".abf-chat-message { grid-area: 1 / 2; }",archive.read("EPUB/style/main.css"))
            body=doc.find(".//{*}div[@class='chapter-body']")
            transcript=body.find("{*}ol[@class='abf-chat']")
            sidenote=body.find("{*}div[@class='abf-sidenote']")
            self.assertLess(list(body).index(transcript),list(body).index(sidenote))
            for node, turn in zip(transcript,chat["turns"],strict=True):
                self.assertEqual(node.get("class"),"abf-chat-"+turn["side"])
                self.assertEqual(node.findtext(".//{*}strong"),turn["speaker"])
                self.assertEqual(node.findtext(".//{*}p[@class='abf-chat-message']"),turn["message"])
            cite=sidenote.find(".//{*}a[@id='abf-sidenote-ref']")
            note=sidenote.find(".//{*}aside[@role='note']")
            self.assertIn(side["note"],"".join(note.itertext()))
            self.assertEqual(cite.get("href"),"#"+note.get("id"))
            self.assertEqual(note.find(".//{*}a").get("href"),"#"+cite.get("id"))
            self.assertEqual(source.read_bytes(),source_text)
