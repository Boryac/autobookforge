import ast
from dataclasses import replace
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_self_check import AuthoredSelfCheck
from autobookforge.core.authored_witness_comparison import load_authored_witness_comparison
from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class WitnessfolioLayoutTest(unittest.TestCase):
    def test_cli_declares_and_hands_off_the_local_manifest(self):
        cli = (Path(__file__).resolve().parents[1] / "src/autobookforge/cli.py").read_text(encoding="utf-8")
        convert = next(node for node in ast.parse(cli).body
                       if isinstance(node, ast.FunctionDef) and node.name == "convert")
        names = [arg.arg for arg in convert.args.args]
        default = convert.args.defaults[names.index("authored_witness_comparison")
                                        - (len(names) - len(convert.args.defaults))]
        self.assertEqual(default.args[1].value, "--authored-witness-comparison")
        code = ast.unparse(convert)
        self.assertIn("witness = load_authored_witness_comparison(authored_witness_comparison)", code)
        self.assertIn("authored_witness_comparison=witness", code)

    def test_registered_layout_and_exact_pipeline_pair(self):
        guide = (Path(__file__).resolve().parents[1] / "docs/AUTHORED-WITNESS-COMPARISON.md").read_text(encoding="utf-8")
        blocks = [part.split("\n", 1)[1].rstrip("\n") for part in guide.split(chr(96)*3)[1::2]]
        self.assertEqual(normalize_style("异文校勘"), "witnessfolio")
        self.assertIn("witnessfolio", {style["id"] for style in style_choices()})
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source, manifest = root / "book.txt", root / "witness.json"
            manifest.write_text(blocks[0], encoding="utf-8")
            spec = load_authored_witness_comparison(manifest)
            raw = (blocks[1] + "\n读毕，仍依原稿继续。\n").encode()
            source.write_bytes(raw)
            output = []
            for style in ("witnessfolio", "literary"):
                result = AutoBookPipeline().run(str(source), PipelineOptions(
                    title="异文样本", author="编辑", style=style, correct_level=0, cover=False,
                    font_embed="none", output_dir=str(root / style), authored_witness_comparison=spec,
                ))
                self.assertTrue(result.success, result.message)
                with ZipFile(result.output_files["epub"]) as epub:
                    output.append([epub.read(member) for member in
                                   ("EPUB/chap_0000.xhtml", "EPUB/nav.xhtml", "EPUB/style/main.css")])
            a, b = output
            self.assertEqual(a[:2], b[:2])
            self.assertIn(b"repeat(2, minmax(0, 1fr))", a[2])
            self.assertIn(b"@container abf-witness-measure (min-width: 42em)", a[2])
            self.assertIn(b"padding-inline: clamp(.85rem, 3vw, 1.5rem);", a[2])
            self.assertNotIn(b"repeat(2, minmax(0, 1fr))", b[2])
            page = ET.fromstring(a[0])
            witness = page.find(".//{*}section[@class='abf-witness-comparison']")
            self.assertEqual(witness[0].text, spec.heading)
            self.assertEqual([(p[0].text, p[1].text) for p in witness[1:3]],
                             [(item.label, item.reading) for item in spec.witnesses])
            self.assertEqual([p.text for p in witness[3][1:]], [spec.decision.statement, spec.decision.reason])
            self.assertIn("读毕，仍依原稿继续。", "".join(page.itertext()))
            self.assertEqual(source.read_bytes(), raw)

            opts = PipelineOptions(title="异文样本", style="witnessfolio", correct_level=0, cover=False,
                                   output_dir=str(root / "reject"), authored_witness_comparison=spec)
            overlap = AuthoredSelfCheck(0, "题目", ("甲", "乙"), "甲", "解释")
            for bad in (replace(opts, correct_level=2), replace(opts, vertical=True),
                        replace(opts, authored_self_check=overlap),
                        replace(opts, llm=True), replace(opts, authored_witness_comparison=None),
                        replace(opts, authored_witness_comparison=replace(spec, chapter_index=3))):
                result = AutoBookPipeline().run(str(source), bad)
                self.assertFalse(result.success)
                self.assertFalse((root / "reject").exists())
            unresolved = replace(spec, decision=None)
            source.write_text("\n".join(blocks[1].splitlines()[:-2]), encoding="utf-8")
            result = AutoBookPipeline().run(str(source), replace(opts, authored_witness_comparison=unresolved,
                                                                  output_dir=str(root / "unresolved")))
            self.assertTrue(result.success, result.message)
            with ZipFile(result.output_files["epub"]) as epub:
                page = ET.fromstring(epub.read("EPUB/chap_0000.xhtml"))
                witness = page.find(".//{*}section[@class='abf-witness-comparison']")
                self.assertEqual(len(witness), 3)
                self.assertIsNone(witness.find("{*}aside"))
            for dirty in (blocks[1].replace("甲本", "上一章 下一章 返回目录\n甲本", 1),
                          blocks[1].replace("渡口异文", "~~~txt\n渡口异文", 1) + "\n~~~"):
                source.write_text(dirty, encoding="utf-8")
                result = AutoBookPipeline().run(str(source), opts)
                self.assertFalse(result.success, result.message)
                self.assertIn("原稿异文", result.message)
                self.assertFalse((root / "reject").exists())
