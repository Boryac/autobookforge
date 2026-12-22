import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.annals_manifest import load_annal_record
from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class GazetteerLayoutTest(unittest.TestCase):
    def test_date_band_and_editorial_margin_preserve_exact_native_record(self):
        self.assertEqual(normalize_style("方志"), "gazetteer")
        self.assertIn({"id": "gazetteer", "label": "方志（候选）", "file": "gazetteer.css"}, style_choices())
        before = "下列节录保留档案原写法。"
        after = "另有一份记录未见署期。"
        ordinary = "溪边的读书人正等待换渡。"
        data = dict(chapter_index=0, date="九月既望", record="巡堤者在木牌上新刻了第四道水线。",
                    editorial_note="附注：原稿用旧尺，未注明长度，暂不可互换。")
        rows = ["第一章 巡堤记", before, data["date"], data["record"], data["editorial_note"],
                after, "第二章 渡口随笔", ordinary]
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source = root / "district.txt"
            source.write_text("\n\n".join(rows), encoding="utf-8")
            manifest = root / "annals.json"
            manifest.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
            chosen = load_annal_record(manifest)
            pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))
            outputs = []
            for style in ("方志", "literary"):
                result = pipeline.run(str(source), PipelineOptions(output_dir=str(root / style), style=style,
                    cover=False, llm=False, correct_level=0, font_embed="none", use_cache=False, annal_record=chosen))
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
                first, annal, last = list(doc.find(".//*[@class='chapter-body']"))
                self.assertEqual((first.text, last.text), (before, after))
                self.assertEqual([el.tag.rsplit("}", 1)[-1] for el in annal], ["header", "p", "aside"])
                self.assertEqual([el.text for el in annal], [data[k] for k in ("date", "record", "editorial_note")])
                self.assertIsNone(doc.find(".//{*}time"))
                non_annal = ET.fromstring(selected.read("EPUB/chap_0001.xhtml"))
                self.assertIsNone(non_annal.find(".//*[@class='annal-entry']"))
                self.assertEqual(non_annal.find(".//*[@class='chapter-body']/{*}p").text, ordinary)
                css = selected.read("EPUB/style/main.css")
                for marker in (b"> .annal-entry {\n  display: block;", b"@container abf-annal-measure (min-width: 42em)",
                               b"grid-template-columns: minmax(0, 2.15fr) minmax(0, 1fr);",
                               b"> .annal-date { grid-column: 1 / -1; }",
                               b"> .annal-record { grid-column: 1; }"):
                    self.assertIn(marker, css)
                self.assertNotIn(b"2.15fr", control.read("EPUB/style/main.css"))
