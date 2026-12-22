import ast
from dataclasses import replace
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_research_folio import (
    AuthoredResearchFolio, ResearchArticle, load_authored_research_folio, locate_research_source,
    parse_authored_research_folio, prepare_authored_research_folio,
)
from autobookforge.core.authored_self_check import AuthoredSelfCheck
from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

ROOT = Path(__file__).resolve().parents[1]
HEADINGS = ("第一章 水文资料", "第二章 版式资料")
PAPERS = (
    ResearchArticle(0, "河口水位 <原始> & 季节比较", "作者：林宁", "实地记录的三个季度作对照。", "河口；水位；观测"),
    ResearchArticle(1, "纸张尺寸观察", "作者：陈原", "比较作者亲自测量的两组纸张。"),
)
COPY = "这里开始是论文的正式正文，内容保留原稿的阅读次序。"


def encode(papers=PAPERS):
    return json.dumps({"articles": [{key: value for key, value in vars(paper).items() if value is not None}
                                    for paper in papers]}, ensure_ascii=False).encode()


def front(paper):
    return "\n".join(x for x in (paper.heading, paper.byline, paper.abstract, paper.keywords) if x is not None)


class ResearchfolioLayoutTest(unittest.TestCase):
    def test_registered_cli_local_manifest_and_strict_input(self):
        cli = (ROOT / "src/autobookforge/cli.py").read_text(encoding="utf-8")
        convert = next(node for node in ast.parse(cli).body
                       if isinstance(node, ast.FunctionDef) and node.name == "convert")
        code = ast.unparse(convert)
        self.assertIn("--authored-research-folio", code)
        self.assertIn("research = load_authored_research_folio(authored_research_folio)", code)
        self.assertIn("authored_research_folio=research", code)
        self.assertEqual(normalize_style("论文页"), "researchfolio")
        self.assertIn("researchfolio", {style["id"] for style in style_choices()})
        self.assertEqual(parse_authored_research_folio(encode()).articles, PAPERS)
        for raw in (b"x"*(32*1024+1), b'{"articles":[],"articles":[]}',
                    encode((replace(PAPERS[0], chapter_index=True),)), encode(tuple(reversed(PAPERS))),
                    encode((PAPERS[0], PAPERS[0])), encode((replace(PAPERS[0], abstract=""),)),
                    encode((replace(PAPERS[0], keywords="甲\n乙"),))):
            with self.subTest(size=len(raw)), self.assertRaises(ValueError):
                parse_authored_research_folio(raw)
        with self.assertRaisesRegex(ValueError, "differ"):
            paper = PAPERS[0]
            prepare_authored_research_folio(BookSplit("合辑", [
                Chapter(0, paper.heading, front(paper) + "\n" + COPY)
            ]), AuthoredResearchFolio((paper,)))
        with self.assertRaisesRegex(ValueError, "outside literal code"):
            locate_research_source("~~~txt\n" + front(PAPERS[0]) + "\n~~~", AuthoredResearchFolio((PAPERS[0],)))

    def test_actual_two_article_edition_exact_control_and_no_inferred_metadata(self):
        text = "\n".join(heading+"\n\n"+front(paper)+"\n\n"+(COPY+"\n")*28
                         for heading,paper in zip(HEADINGS, PAPERS, strict=True))
        source_bytes = text.replace("\n", "\r\n").encode()
        with TemporaryDirectory() as directory:
            tmp = Path(directory)
            source, manifest = tmp/"papers.txt", tmp/"papers.json"
            source.write_bytes(source_bytes)
            manifest.write_bytes(encode())
            selection = load_authored_research_folio(manifest)
            opts = PipelineOptions(title="论文样本", correct_level=0, cover=False, font_embed="none",
                                   authored_research_folio=selection)
            outputs = []
            for layout in ("researchfolio", "literary"):
                result = AutoBookPipeline().run(str(source), replace(opts, style=layout, output_dir=str(tmp/layout)))
                self.assertTrue(result.success, result.message)
                outputs.append(result.output_files["epub"])
            with ZipFile(outputs[0]) as epub, ZipFile(outputs[1]) as control:
                self.assertEqual(epub.read("EPUB/nav.xhtml"), control.read("EPUB/nav.xhtml"))
                css = epub.read("EPUB/style/main.css")
                self.assertIn(b"grid-template-columns: minmax(0, 3fr) minmax(0, 1fr)", css)
                self.assertNotIn(b"grid-template-columns: minmax(0, 3fr) minmax(0, 1fr)", control.read("EPUB/style/main.css"))
                opf = ET.fromstring(epub.read("EPUB/content.opf"))
                creators = [node.text for node in opf.findall(".//{*}creator")]
                self.assertNotIn("林宁", "".join(creators))
                self.assertNotIn("陈原", "".join(creators))
                for chapter,paper in enumerate(PAPERS):
                    path = f"EPUB/chap_{chapter:04d}.xhtml"
                    content = epub.read(path)
                    self.assertEqual(content, control.read(path))
                    chapter_xml = ET.fromstring(content)
                    body = chapter_xml.find(".//*[@class='chapter-body']")
                    metadata = body[0]
                    self.assertEqual(metadata.get("class"), "abf-research-front")
                    header, details = metadata
                    self.assertEqual(metadata.get("aria-labelledby"), header[0].get("id"))
                    self.assertEqual([x.text for x in header], [paper.heading, paper.byline])
                    self.assertEqual(details[0].findtext("{*}p"), paper.abstract)
                    keywords = details.find("{*}section[@class='abf-research-keywords']")
                    if paper.keywords is None:
                        self.assertIsNone(keywords)
                    else:
                        self.assertEqual(keywords.findtext("{*}p"), paper.keywords)
                        self.assertIn(b"&lt;", content)
                        self.assertIn(b"&amp;", content)
                    self.assertEqual(len(body)-1, 28)
                    self.assertTrue(all(x.text.strip() == COPY for x in body[1:]))
            self.assertEqual(source.read_bytes(), source_bytes)
            reject = replace(opts, style="researchfolio", output_dir=str(tmp/"reject"))
            overlap = AuthoredSelfCheck(0, "题目", ("甲", "乙"), "甲", "解释")
            wrong_chapter = AuthoredResearchFolio((replace(PAPERS[0], chapter_index=2),))
            for bad in (replace(reject, llm=True), replace(reject, vertical=True), replace(reject, correct_level=2),
                        replace(reject, authored_research_folio=None), replace(reject, authored_self_check=overlap),
                        replace(reject, authored_research_folio=wrong_chapter)):
                self.assertFalse(AutoBookPipeline().run(str(source), bad).success)
                self.assertFalse((tmp/"reject").exists())
            for changed in (text.replace(PAPERS[0].abstract, "摘要已更改。", 1),
                            text.replace(PAPERS[0].byline, "上一章 下一章 返回目录\n"+PAPERS[0].byline, 1),
                            text.replace(PAPERS[0].heading, COPY+"\n"+PAPERS[0].heading, 1),
                            text+"\n"+front(PAPERS[0])):
                source.write_text(changed, encoding="utf-8")
                self.assertFalse(AutoBookPipeline().run(str(source), reject).success)
                self.assertFalse((tmp/"reject").exists())
