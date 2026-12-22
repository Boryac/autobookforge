from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.public_edition_history import load_public_edition_history
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class PublicEditionHistoryTest(unittest.TestCase):
    def test_exact_opt_in_history_leaf_preserves_chapter_and_nav_order(self):
        with TemporaryDirectory() as directory:
            root=Path(directory);source=root/"book.txt"
            source.write_text("第一章 河岸\n\n原来的手记，一字不改。\n\n第二章 归岸\n\n水边的一封信。作者沿着回岸的石阶整理那一页原始手记。",encoding="utf8")
            before=source.read_bytes()
            payload={"schema":"autobookforge.public-edition-history.v1","public":True,"entries":[
                {"version":"1.0","date":"2025-01-02","changes":["首版 <试读> & 原文"]},
                {"version":"修订版 2","date":"2026-03-04","changes":["整理原注","保留作者署名"]}]}
            manifest=root/"history.json";manifest.write_text(json.dumps(payload,ensure_ascii=False),encoding="utf8")
            history=load_public_edition_history(manifest)
            pipe=AutoBookPipeline(cache_dir=str(root/"cache"))
            baseline=pipe.run(str(source),PipelineOptions(output_dir=str(root/"base"),title="原稿",author="作者示例",cover=False,llm=False,correct_level=0,use_cache=False,font_embed="none"))
            candidate=pipe.run(str(source),PipelineOptions(output_dir=str(root/"history"),title="原稿",author="作者示例",cover=False,llm=False,correct_level=0,use_cache=False,font_embed="none",public_edition_history=history))
            self.assertTrue(baseline.success,baseline.message)
            self.assertTrue(candidate.success,candidate.message)
            self.assertEqual(source.read_bytes(),before)
            with ZipFile(baseline.output_files["epub"]) as a, ZipFile(candidate.output_files["epub"]) as b:
                name="EPUB/abf-edition-history.xhtml"
                self.assertNotIn(name,a.namelist())
                for n in ("EPUB/chap_0000.xhtml","EPUB/chap_0001.xhtml"):
                    self.assertEqual(a.read(n),b.read(n))
                page=ET.fromstring(b.read(name))
                self.assertEqual([x.text for x in page.findall(".//{*}h2")],["1.0","修订版 2"])
                self.assertEqual([x.text for x in page.findall(".//{*}section/{*}ol/{*}li/{*}p")],["2025-01-02","2026-03-04"])
                self.assertEqual([x.text for x in page.findall(".//{*}ul/{*}li")],["首版 <试读> & 原文","整理原注","保留作者署名"])
                opf=ET.fromstring(b.read("EPUB/content.opf"))
                self.assertEqual(opf.findall(".//{*}spine/{*}itemref")[-1].get("idref"),"abf_edition_history")
                nav=ET.fromstring(b.read("EPUB/nav.xhtml"))
                self.assertEqual(nav.findall(".//{*}a")[-1].get("href"),"abf-edition-history.xhtml")
                self.assertFalse(opf.findall(".//{*}publisher"))
            self.assertTrue(candidate.epub_check["ok"])

    def test_private_invalid_or_stale_schema_refuses_before_output(self):
        with TemporaryDirectory() as directory:
            root=Path(directory);p=root/"history.json"
            base={"schema":"autobookforge.public-edition-history.v1","public":True,"entries":[{"version":"1","date":"2025-01-01","changes":["Test"]},{"version":"2","date":"2026-01-01","changes":["Second"]}]}
            for bad in (base|{"public":False},base|{"private_notes":"private"},base|{"entries":list(reversed(base["entries"]))},base|{"entries":[base["entries"][0],base["entries"][0]]},base|{"entries":[base["entries"][0],dict(base["entries"][1],date="2026-02-30")]}):
                p.write_text(json.dumps(bad),encoding="utf8")
                with self.assertRaises(ValueError):load_public_edition_history(p)
            p.write_text('{"schema":"autobookforge.public-edition-history.v1","public":false,"public":true,"entries":[]}',encoding="utf8")
            with self.assertRaises(ValueError):
                load_public_edition_history(p)
            p.write_text(json.dumps(base),encoding="utf8")
            source=root/"book.txt";source.write_text("第一章 Test\n\nAuthored text.",encoding="utf8")
            plan=load_public_edition_history(p)
            result=AutoBookPipeline(cache_dir=str(root/"cache")).run(str(source),PipelineOptions(output_dir=str(root/"bad"),formats=["epub","mobi"],cover=False,correct_level=0,public_edition_history=plan))
            self.assertFalse(result.success)
            self.assertFalse((root/"bad").exists())
            vertical=AutoBookPipeline(cache_dir=str(root/"cache")).run(str(source),PipelineOptions(output_dir=str(root/"vertical"),vertical=True,cover=False,correct_level=0,public_edition_history=plan))
            self.assertFalse(vertical.success)
            self.assertFalse((root/"vertical").exists())
            preview=AutoBookPipeline(cache_dir=str(root/"cache")).run(str(source),PipelineOptions(output_dir=str(root/"preview"),dry_run=True,cover=False,correct_level=0,public_edition_history=plan))
            self.assertTrue(preview.success,preview.message)
            self.assertFalse((root/"preview").exists())
