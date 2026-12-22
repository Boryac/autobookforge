import ast
from dataclasses import replace
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_stanza_pairs import load_stanza_pairs
from autobookforge.core.epub_builder import build_epub, style_choices
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from test_authored_stanza_pairs import PAIRS, ROWS, data

ROOT = Path(__file__).resolve().parents[1]
FIRST = "\u7b2c\u4e00\u7ae0 \u65e5\u66ae"
SECOND = "\u7b2c\u4e8c\u7ae0 \u6865\u4e0b"
BEFORE = ("The author labels this evening and morning pair without aligning individual lines. "
          "Read each complete language pane independently before comparing its neighbor.")
AFTER = "This note follows the complete paired sequence and does not belong to either stanza."
OTHER = ("This separate sketch takes place below a bridge. It contains ordinary paragraphs only, "
         "and leaves the two translated poems in the first chapter unchanged and separate.")


class StanzaPairLayoutTest(unittest.TestCase):
    def test_registered_style_and_local_cli_option(self):
        fn = next(node for node in ast.parse((ROOT/"src/autobookforge/cli.py").read_text(encoding="utf8")).body
                  if isinstance(node, ast.FunctionDef) and node.name=="convert")
        code = ast.unparse(fn)
        self.assertTrue("--authored-stanza-pairs" in code)
        self.assertIn("load_stanza_pairs(authored_stanza_pairs)", code)
        self.assertRegex(code, r"authored_stanza_pairs=[a-z_]+")
        self.assertIn("stanzapair", {s["id"] for s in style_choices()})

    def test_real_native_pair_preserves_direction_unequal_lines_and_complete_prose(self):
        raw = "\r\n".join((FIRST, "", BEFORE, "", *ROWS, "", AFTER, "", SECOND, "", OTHER)).encode()
        with TemporaryDirectory() as parent:
            root = Path(parent)
            source = root/"two-poems.txt"
            source.write_bytes(raw)
            manifest = root/"stanzas.json"
            manifest.write_text(json.dumps({**data(), "chapter_index":0}, ensure_ascii=False), encoding="utf8")
            selection = load_stanza_pairs(manifest)
            opts = PipelineOptions(title="A river after dark", author="Synthetic Author", correct_level=0,
                                   llm=False, cover=False, font_embed="none", authored_stanza_pairs=selection)
            outputs = []
            for style in ("stanzapair","literary"):
                result = AutoBookPipeline().run(str(source), replace(opts, style=style, output_dir=str(root/style)))
                self.assertTrue(result.success, result.message)
                outputs.append(result.output_files["epub"])
            with ZipFile(outputs[0]) as candidate, ZipFile(outputs[1]) as control:
                for name in ("chap_0000.xhtml","chap_0001.xhtml","nav.xhtml"):
                    self.assertEqual(candidate.read("EPUB/"+name), control.read("EPUB/"+name))
                self.assertIn(b"minmax(0, 1fr) minmax(0, 1fr)", candidate.read("EPUB/style/main.css"))
                self.assertNotIn(b".abf-stanza-rails", control.read("EPUB/style/main.css"))
                selected = ET.fromstring(candidate.read("EPUB/chap_0000.xhtml"))
                body = selected.find(".//*[@class='chapter-body']")
                self.assertEqual(body[0].text, BEFORE)
                self.assertEqual(body[-1].text, AFTER)
                self.assertEqual(len(body),3)
                groups = body[1]
                self.assertEqual(groups.get("class"), "abf-stanza-pairs")
                for group, pair in zip(groups, PAIRS, strict=True):
                    self.assertEqual(group[0].text, pair["heading"])
                    for pane, role in zip(group[1], ("source","translation"), strict=True):
                        row = pair[role]
                        self.assertEqual((pane.get("dir"),pane.get("lang"),pane[0].text),
                                         (row["dir"],row["lang"],row["label"]))
                        self.assertEqual(pane.get("{http://www.w3.org/XML/1998/namespace}lang"),row["lang"])
                        stanza = pane[1]
                        self.assertEqual([node.text for node in stanza.findall("{*}span")],row["lines"])
                        self.assertEqual(len(stanza.findall("{*}br")),len(row["lines"])-1)
                second = ET.fromstring(candidate.read("EPUB/chap_0001.xhtml"))
                self.assertEqual(second.find(".//*[@class='chapter-body']")[0].text, OTHER)
                def spine(zipfile):
                    opf=ET.fromstring(zipfile.read("EPUB/content.opf"))
                    manifest_ids={i.get("id"):i.get("href") for i in opf.findall(".//{*}manifest/{*}item")}
                    return [manifest_ids[i.get("idref")] for i in opf.findall(".//{*}spine/{*}itemref")]
                self.assertEqual(spine(candidate),spine(control))
            self.assertEqual(source.read_bytes(),raw)
            deny=replace(opts,style="stanzapair",output_dir=str(root/"deny"))
            for bad in (replace(deny,authored_stanza_pairs=None), replace(deny,llm=True),
                        replace(deny,correct_level=1), replace(deny,vertical=True),
                        replace(deny,page_ornament="segment"), replace(deny,formats=["pdf"]),
                        replace(deny,authored_stanza_pairs=replace(selection,chapter_index=1))):
                self.assertFalse(AutoBookPipeline().run(str(source),bad).success)
                self.assertFalse((root/"deny").exists())
            for changed in (raw.replace(ROWS[3].encode(),b"Rewrite forbidden",1),
                            raw+b"\r\n"+ROWS[0].encode(), raw.replace(ROWS[0].encode(),b"~~~\r\n"+ROWS[0].encode(),1)):
                source.write_bytes(changed)
                self.assertFalse(AutoBookPipeline().run(str(source),deny).success)
                self.assertFalse((root/"deny").exists())
            untouched=root/"unwritten.epub"
            with self.assertRaises(ValueError):
                build_epub(BookSplit("Book",[Chapter(0,FIRST,BEFORE)]),str(untouched),style="stanzapair")
            self.assertFalse(untouched.exists())
