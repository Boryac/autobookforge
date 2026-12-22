import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_composition import load_authored_composition
from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class InterviewDeskLayoutTest(unittest.TestCase):
    def test_editorial_questions_and_inset_answers_do_not_change_reading_order(self):
        self.assertEqual(normalize_style("访谈"), "interviewdesk")
        self.assertIn({"id": "interviewdesk", "label": "访谈（候选）", "file": "interviewdesk.css"}, style_choices())
        interview_title, letter_title = "第一章 河岸访谈", "第二章 后记书札"
        before, after = "这是当天的访谈记录。", "访谈结束后我们把笔记归档。"
        exchanges = [
            {"question": "最初为什么要绘制测绘草图？",
             "answer": ["河岸潮痕变化很快。", "图上记录了每次观察前后的位置。"]},
            {"question": "测绘手册里那一处较长的名称指什么？",
             "answer": ["试验编号" + "SurveyArchiveLabel" * 11 + "只是工作名称。"]},
            {"question": "谁来保存这些图册？",
             "answer": ["由小组负责。", "原稿和校注分别保存。", "读者可以逐份核对。"]},
        ]
        letter = {"chapter_index": 1, "date": "五月初六", "salutation": "读者您好：",
                  "paragraphs": ["近日已将河岸的插图补齐。"], "signoff": "小沈 敬上"}
        source_rows = [interview_title, before,
                       *(line for item in exchanges for line in (item["question"], *item["answer"])),
                       after, letter_title, "后记收了一封原信。", letter["date"], letter["salutation"],
                       *letter["paragraphs"], letter["signoff"], "信件后来随图册存档。"]
        with TemporaryDirectory() as temp:
            root = Path(temp)
            source = root / "record.txt"
            source.write_text("\n\n".join(source_rows), encoding="utf-8")
            path = root / "composition.json"
            for name, payload in (
                ("interview.json", {"chapter_index": 0, "exchanges": exchanges}),
                ("letter.json", letter),
                (path.name, {"schema": "autobookforge.authored-composition.v1", "placements": [
                    {"kind": "interview", "chapter_title": interview_title, "selection": "interview.json"},
                    {"kind": "letter", "chapter_title": letter_title, "selection": "letter.json"},
                ]}),
            ):
                (root / name).write_text(json.dumps(payload, ensure_ascii=False), encoding="utf-8")
            plan = load_authored_composition(path)
            pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))
            outputs = []
            for style in ("访谈", "literary"):
                result = pipeline.run(str(source), PipelineOptions(
                    output_dir=str(root / style), style=style, cover=False, correct_level=0,
                    font_embed="none", use_cache=False, authored_composition=plan,
                ))
                self.assertTrue(result.success, result.message)
                self.assertTrue(result.epub_check["ok"])
                outputs.append(result.output_files["epub"])
            with ZipFile(outputs[0]) as desk, ZipFile(outputs[1]) as literary:
                self.assertEqual(desk.namelist(), literary.namelist())
                for name in ("EPUB/chap_0000.xhtml", "EPUB/chap_0001.xhtml", "EPUB/nav.xhtml"):
                    self.assertEqual(desk.read(name), literary.read(name))
                first = ET.fromstring(desk.read("EPUB/chap_0000.xhtml"))
                head = first.find("{*}head")
                for link in head.findall("{*}link[@rel='stylesheet']"):
                    head.remove(link)
                start, section, end = list(first.find(".//*[@class='chapter-body']"))
                self.assertEqual((start.text, end.text), (before, after))
                pairs = list(section.find("{*}dl"))
                self.assertEqual([el.tag.rsplit("}", 1)[-1] for el in pairs], ["dt", "dd"] * len(exchanges))
                for index, item in enumerate(exchanges):
                    self.assertEqual(pairs[index * 2].text, item["question"])
                    self.assertEqual([el.text for el in pairs[index * 2 + 1]], item["answer"])
                second = ET.fromstring(desk.read("EPUB/chap_0001.xhtml"))
                self.assertIsNotNone(second.find(".//*[@class='abf-letter']"))
                self.assertIsNone(second.find(".//*[@class='abf-interview']"))
                css = desk.read("EPUB/style/main.css")
                for marker in (b"section.abf-interview > dl { display: block; }",
                               b"break-after: avoid;", b"overflow-wrap: anywhere;",
                               b"@media screen and (min-width: 48em)", b"margin-inline-start: 15%"):
                    self.assertIn(marker, css)
                self.assertNotIn(b"margin-inline-start: 15%", literary.read("EPUB/style/main.css"))
