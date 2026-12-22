import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_composition import load_authored_composition
from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class ThresholdFolioLayoutTest(unittest.TestCase):
    def test_leading_epigraph_and_verse_leave_nonopening_quotes_as_prose(self):
        self.assertEqual(normalize_style("题辞"), "thresholdfolio")
        self.assertIn({"id": "thresholdfolio", "label": "题辞（候选）", "file": "thresholdfolio.css"}, style_choices())
        title_a, title_b = "第一章 雾桥", "第二章 河堤"
        quote_a, attr_a = "那天早晨，桥面上的雾没有散。", "摘自值守人札记。"
        quote_b, attr_b = "每一道水痕都留下日期。", "见北段巡查簿。"
        first_prose = "下了雨以后，刻度牌旁的纸被移到了檐下。"
        later_prose = "先看河堤的里侧，才能找到用于记号的低墙。"
        tail = "天色晚了，大家整理记录后各自回家。"
        stanzas = [["雨后木桥凉。", "薄雾上廊窗。"], ["河缓见微光。"]]
        rows = [title_a, quote_a, attr_a, first_prose, *stanzas[0], *stanzas[1], tail,
                title_b, later_prose, quote_b, attr_b, "记录后来被重新抄写。"]
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source = root / "field.txt"
            source.write_text("\n\n".join(rows), encoding="utf-8")
            manifest = root / "composition.json"
            selections = []
            for name, kind, chapter, index, data in (
                ("lead", "epigraph", title_a, 0, {"quote": quote_a, "attribution": attr_a}),
                ("verse", "verse", title_a, 0, {"stanzas": stanzas}),
            ):
                child = root / (name + ".json")
                child.write_text(json.dumps({"chapter_index": index, **data}, ensure_ascii=False), encoding="utf-8")
                selections.append({"kind": kind, "chapter_title": chapter, "selection": child.name})
            manifest.write_text(json.dumps({"schema": "autobookforge.authored-composition.v2",
                                            "placements": selections}, ensure_ascii=False), encoding="utf-8")
            chosen = load_authored_composition(manifest)
            pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))
            outputs = []
            for style in ("题辞", "versefolio"):
                result = pipeline.run(str(source), PipelineOptions(output_dir=str(root / style), style=style,
                    cover=False, llm=False, correct_level=0, font_embed="none", use_cache=False,
                    authored_composition=chosen))
                self.assertTrue(result.success, result.message)
                self.assertTrue(result.epub_check["ok"])
                outputs.append(result.output_files["epub"])
            with ZipFile(outputs[0]) as selected, ZipFile(outputs[1]) as control:
                self.assertEqual(selected.namelist(), control.namelist())
                for name in ("EPUB/chap_0000.xhtml", "EPUB/chap_0001.xhtml", "EPUB/nav.xhtml"):
                    self.assertEqual(selected.read(name), control.read(name))

                def body(index):
                    doc = ET.fromstring(selected.read(f"EPUB/chap_{index:04d}.xhtml"))
                    head = doc.find("{*}head")
                    for link in head.findall("{*}link[@rel='stylesheet']"):
                        head.remove(link)
                    return list(doc.find(".//*[@class='chapter-body']"))

                opening, intro, verse, ending = body(0)
                nonopening, ordinary_quote, ordinary_byline, _ = body(1)
                self.assertEqual(opening.get("class"), "chapter-epigraph")
                self.assertEqual(opening.findtext("{*}blockquote/{*}p"), quote_a)
                self.assertEqual(opening.findtext("{*}figcaption"), attr_a)
                self.assertEqual((ordinary_quote.text, ordinary_byline.text), (quote_b, attr_b))
                self.assertTrue(ordinary_quote.tag.endswith("}p"))
                self.assertEqual((intro.text, ending.text, nonopening.text), (first_prose, tail, later_prose))
                self.assertEqual([[s.text for s in stanza.findall("{*}span")] for stanza in verse], stanzas)
                css = selected.read("EPUB/style/main.css")
                for marker in (b"@media screen and (min-width: 48em)",
                               b"selector(.chapter-body:has(> .chapter-epigraph:first-child + p))",
                               b"grid-template-columns: minmax(0, 1fr) minmax(0, 2fr);",
                               b"> * { grid-column: 1 / -1; }",
                               b".chapter-epigraph:first-child:has(+ p)"):
                    self.assertIn(marker, css)
                self.assertNotIn(b".chapter-epigraph:first-child:has(+ p)", control.read("EPUB/style/main.css"))
