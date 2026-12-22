from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core import ornaments
from autobookforge.core.splitter import Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class FencedCodeEpubTest(unittest.TestCase):
    def test_actual_pipeline_preserves_literal_characters_blank_rows_and_escaped_html(self):
        first = "    x =  2  \n\n\t<demo> & Value\n  ```\n"
        second = "\n  e\u0301 = 'literal'\n"
        source = ("Technical witness\n\n\u7b2c\u4e00\u7ae0 Working examples\n\n"
                  "Before inert material.\n\n````python\n" + first + "````\n\n"
                  "Between blocks.\n\n~~~text ignored metadata\n" + second + "~~~~\n\nAfter both blocks.\n")
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            manuscript = root / "technical.txt"
            manuscript.write_bytes(source.encode("utf8"))
            result = AutoBookPipeline(cache_dir=str(root / "cache")).run(str(manuscript), PipelineOptions(
                output_dir=str(root / "out"), cover=False, correct_level=0, use_cache=False,
                font_embed="none", page_ornament="none"))
            self.assertTrue(result.success, result.message)
            self.assertTrue(result.epub_check["ok"], result.epub_check)
            with ZipFile(result.output_files["epub"]) as archive:
                documents = [ET.fromstring(archive.read(name)) for name in archive.namelist()
                             if name.startswith("EPUB/chap_") and name.endswith(".xhtml")]
                panes = [pane for doc in documents for pane in doc.findall(".//{*}pre[@class='abf-literal-code']")]
                self.assertEqual(len(panes), 2)
                for pane, exact in zip(panes, (first, second), strict=True):
                    code, = list(pane)
                    self.assertTrue(code.tag.endswith("}code"))
                    self.assertEqual(code.attrib, {})
                    self.assertEqual(code.text, exact)
                    self.assertEqual(list(code), [])
                body = next(parent for doc in documents for parent in doc.findall(".//*[@class='chapter-body']")
                            if parent.findall("{*}pre"))
                excerpt = list(body)[-5:]
                self.assertEqual([node.tag.rsplit("}", 1)[-1] for node in excerpt], ["p", "pre", "p", "pre", "p"])
                self.assertEqual([excerpt[index].text for index in (0, 2, 4)],
                                 ["Before inert material.", "Between blocks.", "After both blocks."])
                self.assertIn(b"white-space: pre-wrap", archive.read("EPUB/style/main.css"))
            self.assertEqual(manuscript.read_bytes(), source.encode("utf8"))

    def test_legacy_nonfence_text_and_unclosed_markers_do_not_create_code_blocks(self):
        raw = "A literal-looking caption.\n    four spaces are not a fence\n`` offered with two markers\n```unclosed\nnot guessed"
        markup = ornaments.chapter_xhtml(Chapter(0, "Witness", raw), ornament="none")
        self.assertNotIn("<pre", markup)
        self.assertIn("<p>four spaces are not a fence</p>", markup)
        self.assertIn("<p>```unclosed</p>", markup)

    def test_authored_markup_or_figure_cannot_consume_fence_rows(self):
        chapter = Chapter(0, "Witness", "Before.\n```\n\ncode\n```\nAfter.")
        for index in (1, 2, 3, 4):
            with self.subTest(index=index), self.assertRaisesRegex(ValueError, "literal code fence"):
                ornaments.chapter_xhtml(chapter, _authored_blocks={index: "<p>overwrite</p>"})
            with self.assertRaisesRegex(ValueError, "literal code fence"):
                ornaments.chapter_xhtml(chapter, _figure=(index, "<figure/>"))
        accepted = ornaments.chapter_xhtml(chapter, _authored_blocks={5: "<p>Declared outside the fence.</p>"})
        self.assertIn("<p>Declared outside the fence.</p>", accepted)
