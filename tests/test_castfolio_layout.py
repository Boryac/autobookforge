import ast
from dataclasses import replace
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_castfolio import CASTFOLIO_PATH, CASTFOLIO_VOCAB, load_castfolio
from autobookforge.core.epub_builder import build_epub, style_choices
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from test_authored_castfolio import LINES, ROSTER, GROUPS, declaration

ROOT = Path(__file__).resolve().parents[1]
EPUB = "http://www.idpf.org/2007/ops"
FIRST = "\u7b2c\u4e00\u7ae0 \u591c\u5de1"
SECOND = "\u7b2c\u4e8c\u7ae0 \u706f\u706b"
PROSE1 = ("The bell rang twice in the watchroom, but nobody moved to open the lantern. "
          "Someone checked the far window after a moment, and the others stayed by the table.")
PROSE2 = ("This was a separate evening, recorded in a different notebook from the watchroom incident. "
          "The watchmen met by the eastern corridor to review a fresh disturbance before the rain began.")


class CastfolioLayoutTest(unittest.TestCase):
    def test_style_and_exact_cli_loader(self):
        path = ROOT / "src/autobookforge/cli.py"
        statement = next(n for n in ast.parse(path.read_text(encoding="utf8")).body
                         if isinstance(n, ast.FunctionDef) and n.name == "convert")
        code = ast.unparse(statement)
        self.assertTrue("--authored-castfolio" in code)
        self.assertIn("load_castfolio(authored_castfolio)", code)
        self.assertRegex(code, r"authored_castfolio=[a-z_]+")
        self.assertIn("castfolio", {style["id"] for style in style_choices()})

    def test_real_pipeline_leaf_spine_and_exact_control(self):
        raw = "\r\n".join((FIRST, "", *LINES, "", PROSE1, "", SECOND, "", PROSE2)).encode()
        with TemporaryDirectory() as path:
            root = Path(path)
            source = root / "script.txt"
            source.write_bytes(raw)
            manifest = root / "cast.json"
            manifest.write_text(json.dumps({**declaration(), "first_chapter_title": FIRST}), encoding="utf8")
            cast = load_castfolio(manifest)
            opts = PipelineOptions(title="Watchroom notes", author="Synthetic Author", correct_level=0,
                                   llm=False, cover=False, font_embed="none", authored_castfolio=cast)
            outputs = []
            for style in ("castfolio", "literary"):
                made = AutoBookPipeline().run(str(source), replace(opts, style=style, output_dir=str(root/style)))
                self.assertTrue(made.success, made.message)
                outputs.append(made.output_files["epub"])
            with ZipFile(outputs[0]) as cand, ZipFile(outputs[1]) as ctrl:
                same = (CASTFOLIO_PATH, "chap_0000.xhtml", "chap_0001.xhtml", "nav.xhtml")
                for name in same:
                    self.assertEqual(cand.read("EPUB/"+name), ctrl.read("EPUB/"+name))
                self.assertIn(b".abf-cast-group", cand.read("EPUB/style/main.css"))
                self.assertIn(b"@container abf-cast-measure (min-width: 36em)", cand.read("EPUB/style/main.css"))
                self.assertIn(b"padding-inline: clamp(.85rem, 3vw, 1.5rem);", cand.read("EPUB/style/main.css"))
                self.assertNotIn(b".abf-cast-group", ctrl.read("EPUB/style/main.css"))
                leaf = ET.fromstring(cand.read("EPUB/"+CASTFOLIO_PATH))
                self.assertEqual(leaf.attrib[f"{{{EPUB}}}prefix"], "z3998: "+CASTFOLIO_VOCAB)
                roster = leaf.find(".//*[@class='abf-cast-roster']")
                self.assertEqual(roster.get(f"{{{EPUB}}}type"), "frontmatter z3998:dramatis-personae")
                self.assertEqual(roster[0].text, ROSTER)
                for group, (title, people) in zip(roster[1:], GROUPS, strict=True):
                    self.assertEqual(group[0].text, title)
                    self.assertEqual(tuple((li[0].text, li[1].text) for li in group[1]), people)
                for n, prose in enumerate((PROSE1, PROSE2)):
                    body = ET.fromstring(cand.read(f"EPUB/chap_{n:04d}.xhtml")).find(".//*[@class='chapter-body']")
                    self.assertEqual([x.strip() for x in body.itertext() if x.strip()], [prose])
                nav = ET.fromstring(cand.read("EPUB/nav.xhtml"))
                links = [(a.get("href"), a.text) for a in nav.findall(".//{*}nav[@{"+EPUB+"}type='toc']//{*}a")]
                self.assertEqual(links[0], (CASTFOLIO_PATH, ROSTER))
                self.assertEqual(sum(href==CASTFOLIO_PATH for href,_ in links),1)
                opf = ET.fromstring(cand.read("EPUB/content.opf"))
                ids = {i.get("id"):i.get("href") for i in opf.findall(".//{*}manifest/{*}item")}
                spine = [ids[i.get("idref")] for i in opf.findall(".//{*}spine/{*}itemref")]
                self.assertEqual(spine.count(CASTFOLIO_PATH),1)
                self.assertEqual(spine[spine.index(CASTFOLIO_PATH)+1],"chap_0000.xhtml")
            self.assertEqual(source.read_bytes(),raw)
            reject = replace(opts, style="castfolio", output_dir=str(root/"deny"))
            for bad in (replace(reject, authored_castfolio=None), replace(reject, llm=True),
                        replace(reject, correct_level=1), replace(reject, vertical=True),
                        replace(reject, page_ornament="segment"), replace(reject, formats=["pdf"])):
                self.assertFalse(AutoBookPipeline().run(str(source),bad).success)
                self.assertFalse((root/"deny").exists())
            for changed in (raw.replace(LINES[3].encode(),b"Rewritten role",1),
                            raw+b"\r\n"+ROSTER.encode(), raw.replace(ROSTER.encode(),b"~~~\r\n"+ROSTER.encode(),1)):
                source.write_bytes(changed)
                self.assertFalse(AutoBookPipeline().run(str(source),reject).success)
                self.assertFalse((root/"deny").exists())
            untouched = root/"unwritten.epub"
            with self.assertRaises(ValueError):
                build_epub(BookSplit("Book",[Chapter(0,FIRST,PROSE1)]), str(untouched), style="castfolio")
            self.assertFalse(untouched.exists())
