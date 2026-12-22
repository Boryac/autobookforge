import ast
from dataclasses import replace
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_code_example import load_authored_code_example
from autobookforge.core.authored_self_check import AuthoredSelfCheck
from autobookforge.core.ornaments import chapter_xhtml
from autobookforge.core.splitter import Chapter
from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

ROOT = Path(__file__).resolve().parents[1]


class CodefolioLayoutTest(unittest.TestCase):
    def test_cli_declares_and_hands_off_exact_local_manifest(self):
        cli = (ROOT / "src/autobookforge/cli.py").read_text(encoding="utf-8")
        convert = next(node for node in ast.parse(cli).body
                       if isinstance(node, ast.FunctionDef) and node.name == "convert")
        code = ast.unparse(convert)
        self.assertIn("--authored-code-example", code)
        self.assertIn("code_example = load_authored_code_example(authored_code_example)", code)
        self.assertIn("authored_code_example=code_example", code)
        self.assertEqual(normalize_style("代码例"), "codefolio")
        self.assertIn("codefolio", {item["id"] for item in style_choices()})

    def test_exact_registered_pipeline_content_and_incompatible_source_holds(self):
        guide = (ROOT / "docs/AUTHORED-CODE-EXAMPLE.md").read_text(encoding="utf-8")
        body = guide.split("~~~~text\n", 1)[1].split("\n~~~~", 1)[0]
        manifest = guide.split(chr(96)*3 + "json\n", 1)[1].split("\n" + chr(96)*3, 1)[0]
        data = json.loads(manifest)
        self.assertEqual(data["code_rows"][1], "")
        original = data["code_rows"][-1]
        data["code_rows"][-1] = "\tprint(tag)  "
        body = body.replace(original, data["code_rows"][-1], 1)
        manifest = json.dumps(data, ensure_ascii=False)
        with TemporaryDirectory() as scratch:
            tmp = Path(scratch)
            source, declared = tmp / "manual.txt", tmp / "code-example.json"
            raw = body.replace("\n", "\r\n").encode()
            source.write_bytes(raw)
            declared.write_text(manifest, encoding="utf-8")
            spec = load_authored_code_example(declared)
            opts = PipelineOptions(title="文本课", author="编者", style="codefolio", correct_level=0,
                                   cover=False, font_embed="none", authored_code_example=spec)
            archives = []
            for style in ("codefolio", "literary"):
                result = AutoBookPipeline().run(str(source), replace(opts, style=style, output_dir=str(tmp/style)))
                self.assertTrue(result.success, result.message)
                with ZipFile(result.output_files["epub"]) as epub:
                    archives.append([epub.read(n) for n in ("EPUB/chap_0000.xhtml", "EPUB/nav.xhtml", "EPUB/style/main.css")])
            candidate, control = archives
            self.assertEqual(candidate[:2], control[:2])
            self.assertIn(b"grid-template-columns: minmax(0, 1.6fr) minmax(0, 1fr)", candidate[2])
            self.assertNotIn(b"grid-template-columns: minmax(0, 1.6fr) minmax(0, 1fr)", control[2])
            page = ET.fromstring(candidate[0])
            parent = page.find(".//*[@class='chapter-body']")
            children = list(parent)
            study = parent.find("{*}section[@class='abf-code-study']")
            index = children.index(study)
            before, after = children[index - 1], children[index + 1]
            self.assertIn("先介绍这一段示例。", before.text)
            self.assertIn("继续阅读后文。", after.text)
            self.assertEqual(study.get("aria-labelledby"), study[0].get("id"))
            self.assertEqual(study[0].text, spec.caption)
            self.assertEqual(study[1].find("{*}code").text, "\n".join(spec.code_rows) + "\n")
            self.assertEqual(study[2].text, spec.note)
            self.assertIsNone(study.find(".//{*}script"))
            self.assertEqual(source.read_bytes(), raw)

            reject = replace(opts, output_dir=str(tmp/"reject"))
            overlap = AuthoredSelfCheck(0, "题目", ("甲", "乙"), "甲", "解释")
            for bad in (replace(reject, correct_level=2), replace(reject, vertical=True),
                        replace(reject, llm=True), replace(reject, page_ornament="segment"),
                        replace(reject, authored_self_check=overlap), replace(reject, authored_code_example=None),
                        replace(reject, authored_code_example=replace(spec, chapter_index=3))):
                self.assertFalse(AutoBookPipeline().run(str(source), bad).success)
                self.assertFalse((tmp/"reject").exists())
            chapter = Chapter(spec.chapter_index, "独立", body)
            for loc in (body.splitlines().index(spec.caption), body.splitlines().index(spec.code_rows[0])):
                with self.assertRaisesRegex(ValueError, "cannot overlap"):
                    chapter_xhtml(chapter, _code_example=spec, _authored_blocks={loc: "<p>wrong</p>"})
                with self.assertRaisesRegex(ValueError, "cannot overlap"):
                    chapter_xhtml(chapter, _code_example=spec, _figure=(loc, "<figure/>"))
            fence = chr(96)*3
            for changed in (body.replace(data['code_rows'][-1], '  print(tag)'),
                            body.replace(fence + "\n说明", '说明'),
                            body.replace(spec.caption, spec.caption + "\n上一章 下一章 返回目录"),
                            body + "\n" + body.split("\n", 2)[2]):
                source.write_text(changed, encoding="utf-8")
                self.assertFalse(AutoBookPipeline().run(str(source), reject).success)
                self.assertFalse((tmp/"reject").exists())
