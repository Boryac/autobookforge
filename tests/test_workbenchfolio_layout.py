import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_composition import load_authored_composition
from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class WorkbenchFolioLayoutTest(unittest.TestCase):
    def test_adjacent_technical_components_keep_native_rows_and_source_order(self):
        self.assertEqual(normalize_style("作业台"), "workbenchfolio")
        self.assertIn({"id": "workbenchfolio", "label": "作业台（候选）", "file": "workbenchfolio.css"}, style_choices())
        first, second = "第一章 纸册录入", "第二章 页码复查"
        start, end = "先核对本册的记录范围。", "这一批卡纸随后交回复核。"
        task = dict(title="记录一套纸册", preparation=["准备纸张和铅笔。"],
                    steps=["先在纸上写下索引。", "把编号抄上纸册。"], verification="逐字核查两处索引。")
        table = dict(caption="编号所对应的档位", header=["名称", "归档号"],
                     rows=[["初版", "ArchiveLabel" * 8], ["再版", "第二格"]])
        source_lines = [first, start, task["title"], *task["preparation"], *task["steps"], task["verification"],
                        table["caption"], *[" | ".join(row) for row in [table["header"], *table["rows"]]],
                        end, second, "第二道复核不需要借用上面的表格。"]
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source = root / "manual.txt"
            source.write_text("\n\n".join(source_lines), encoding="utf-8")
            selections = []
            for kind, data in (("procedure", task), ("reference-table", table)):
                child = root / (kind + ".json")
                child.write_text(json.dumps({"chapter_index": 0, **data}, ensure_ascii=False), encoding="utf-8")
                selections.append({"kind": kind, "chapter_title": first, "selection": child.name})
            manifest = root / "composition.json"
            manifest.write_text(json.dumps({"schema": "autobookforge.authored-composition.v2",
                                            "placements": selections}, ensure_ascii=False), encoding="utf-8")
            plan = load_authored_composition(manifest)
            pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))
            outputs = []
            for style in ("作业台", "stepmanual"):
                result = pipeline.run(str(source), PipelineOptions(output_dir=str(root / style), style=style,
                    cover=False, llm=False, correct_level=0, font_embed="none", use_cache=False,
                    authored_composition=plan))
                self.assertTrue(result.success, result.message)
                self.assertTrue(result.epub_check["ok"])
                outputs.append(result.output_files["epub"])
            with ZipFile(outputs[0]) as selected, ZipFile(outputs[1]) as control:
                self.assertEqual(selected.namelist(), control.namelist())
                for name in ("EPUB/chap_0000.xhtml", "EPUB/chap_0001.xhtml", "EPUB/nav.xhtml"):
                    self.assertEqual(selected.read(name), control.read(name))
                doc = ET.fromstring(selected.read("EPUB/chap_0000.xhtml"))
                head = doc.find("{*}head")
                for link in head.findall("{*}link[@rel='stylesheet']"):
                    head.remove(link)
                before, procedure, lookup, after = list(doc.find(".//*[@class='chapter-body']"))
                self.assertEqual((before.text, after.text), (start, end))
                self.assertEqual(procedure.findtext("{*}h2"), task["title"])
                self.assertEqual([el.text for el in procedure.findall(".//{*}ol/{*}li")], task["steps"])
                self.assertEqual(lookup.findtext("{*}caption"), table["caption"])
                self.assertEqual([el.get("scope") for el in lookup.findall(".//{*}th")], ["col", "col", "row", "row"])
                self.assertEqual([["".join(el.itertext()) for el in tr] for tr in lookup.findall("{*}tbody/{*}tr")],
                                 table["rows"])
                self.assertIsNotNone(lookup.find(".//{*}wbr"))
                css = selected.read("EPUB/style/main.css")
                self.assertIn(b"@media screen and (min-width: 58em)", css)
                self.assertIn(b"grid-template-columns: minmax(0, 1.42fr) minmax(0, 1fr);", css)
                self.assertIn(b"selector(.chapter-body:has(> .abf-procedure + .abf-reference-table))", css)
                self.assertNotIn(b"1.42fr", control.read("EPUB/style/main.css"))
