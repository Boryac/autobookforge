from pathlib import Path
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET
from zipfile import ZipFile
import unittest

from autobookforge.core.boilerplate import parse_meta
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class ExplicitAuthorBylineTests(unittest.TestCase):
    def test_actual_epub_neither_consumes_byron_prose_nor_invents_creator(self):
        with TemporaryDirectory() as temp:
            p = Path(temp)
            pipe = AutoBookPipeline(cache_dir=str(p / "cache"))
            cfg = dict(cover=False, llm=False, font_embed="none", use_cache=False, correct_level=0)
            samples = [
                ("Hobby Notes.txt", "Byron looked up at the tower.", "Hobby Notes", "佚名"),
                ("source.txt", "《The Hobby Book by Moonlight 1984》作者：Byron Chen\n\nByron looked up at the tower.",
                 "The Hobby Book by Moonlight 1984", "Byron Chen"),
            ]
            for i, (name, prefix, expected_title, expected_author) in enumerate(samples):
                with self.subTest(name=name):
                    source = p / name
                    raw = prefix + "\n\nThe rest of the manuscript continues independently."
                    source.write_text(raw, encoding="utf-8")
                    result = pipe.run(str(source), PipelineOptions(output_dir=str(p / f"out-{i}"), **cfg))
                    self.assertTrue(result.success, result.message)
                    with ZipFile(result.output_files["epub"]) as epub:
                        opf_path = next(n for n in epub.namelist() if n.endswith(".opf"))
                        opf = ET.fromstring(epub.read(opf_path))
                        self.assertEqual(opf.find(".//{*}title").text, expected_title)
                        self.assertEqual(opf.find(".//{*}creator").text, expected_author)
                        body = ET.fromstring(epub.read("EPUB/chap_0000.xhtml"))
                        self.assertIn("Byron looked up at the tower.", "".join(body.itertext()))
                    self.assertEqual(source.read_text(encoding="utf-8"), raw)

    def test_real_byline_markers_still_work(self):
        for line in ("By Byron Chen", "BY：Byron Chen", "作者：Byron Chen"):
            with self.subTest(line=line):
                metadata = parse_meta([line, "", "First paragraph."])
                self.assertEqual(metadata.author, "Byron Chen")
                self.assertEqual(metadata.consumed, [0])
        metadata = parse_meta([], "Hobby Notes By Byron Chen.txt")
        self.assertEqual((metadata.title, metadata.author), ("Hobby Notes", "Byron Chen"))
