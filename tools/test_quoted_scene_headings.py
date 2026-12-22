from pathlib import Path
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET
from zipfile import ZipFile
import unittest

from autobookforge.core.cleaner import prepare
from autobookforge.core.markers import discover_scene_titles
from autobookforge.core.splitter import split_chapters
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


TURNS = ("「山头有灯」", "『我先前来』", "「潮水停了」", "『若有余声』", "「船里无绳」")


def manuscript(labels):
    return "\n\n".join(part for label in labels for part in (label, "过路的行人散开了。" * 20))


class QuotedSceneHeadingTests(unittest.TestCase):
    def test_dialogue_at_real_default_export_is_body_not_navigation(self):
        raw = manuscript(TURNS)
        prepared = prepare(raw)
        with TemporaryDirectory() as temp:
            p = Path(temp)
            source = p / "dialogue.txt"
            source.write_text(raw, encoding="utf-8")
            result = AutoBookPipeline(cache_dir=str(p / "cache")).run(str(source), PipelineOptions(
                output_dir=str(p / "out"), title="Dialogue Witness", cover=False, llm=False,
                font_embed="none", use_cache=False, correct_level=0,
            ))
            self.assertTrue(result.success, result.message)
            self.assertEqual(result.chapter_count, 1)
            with ZipFile(result.output_files["epub"]) as book:
                nav = ET.fromstring(book.read("EPUB/nav.xhtml"))
                self.assertEqual([a.text for a in nav.iterfind(".//{*}a")], ["Dialogue Witness"])
                chapter = ET.fromstring(book.read("EPUB/chap_0000.xhtml"))
                body = "".join(chapter.find(".//{*}div[@class='chapter-body']").itertext())
                for line in TURNS:
                    self.assertIn(line, body)
                self.assertEqual([body.index(line) for line in TURNS], sorted(body.index(line) for line in TURNS))

        self.assertEqual(prepared.heading_lines, [])
        self.assertEqual(discover_scene_titles(raw.splitlines()), [])

    def test_explicit_numbered_quotes_and_unquoted_short_scene_labels_still_work(self):
        numbered = ("第一章 「渡口」", "第二章 『河声』")
        self.assertEqual([ch.title for ch in split_chapters(manuscript(numbered)).chapters], list(numbered))
        ordinary = ("长堤夜色", "浅岸雾气", "邻船灯火", "水手归来", "晨光散开")
        self.assertEqual([m.raw for m in discover_scene_titles(manuscript(ordinary).splitlines()) if m.raw], list(ordinary))
