import ast
from dataclasses import replace
import json
from pathlib import Path, PurePosixPath
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.chapter_figure import InlineFigureCollection
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.figure_index import (
    FIGURE_INDEX_PATH, FIGURE_INDEX_RETURN_LABEL, FIGURE_INDEX_SCHEMA, FIGURE_INDEX_TITLE,
    load_figure_index,
)
from autobookforge.core.fonts import FontPlan, FontRegistry
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

from test_figure_index import entry, make_fixture

ROOT = Path(__file__).resolve().parents[1]


class FigureIndexEpubTest(unittest.TestCase):
    def test_cli_local_bounded_manifest_and_font_collision_guard(self):
        cli = (ROOT / "src/autobookforge/cli.py").read_text(encoding="utf-8")
        convert = next(node for node in ast.parse(cli).body
                       if isinstance(node, ast.FunctionDef) and node.name == "convert")
        code = ast.unparse(convert)
        self.assertIn("--figure-index", code)
        self.assertIn("selected_index = load_figure_index(figure_index)", code)
        self.assertIn("figure_index=selected_index", code)
        book, specs = make_fixture()
        with TemporaryDirectory() as directory:
            root = Path(directory)
            manifest = root / "index.json"
            manifest.write_text(json.dumps({"schema": FIGURE_INDEX_SCHEMA, "entries": [entry(specs[0])]}), encoding="utf-8")
            pick = load_figure_index(manifest)
            for kind in ("files", "licenses"):
                with self.assertRaisesRegex(ValueError, "conflicts with a supplied font resource"):
                    build_epub(book, str(root / "reject" / "book.epub"),
                               inline_figure=InlineFigureCollection(specs), figure_index=pick,
                               font_plan=SimpleNamespace(**{kind: (("assets/../" + FIGURE_INDEX_PATH.upper(), b"bad"),)}))
                self.assertFalse((root / "reject").exists())
            manifest.write_bytes(b"x"*(32*1024+1))
            with self.assertRaises(ValueError):
                load_figure_index(manifest)

    def test_font_plan_receives_only_validated_visible_figure_and_index_text(self):
        _, fixtures = make_fixture()
        titles = ("第一章 正文", "第二章 正文", "第三章 正文")
        figures = tuple(replace(spec, chapter_title=title, caption=f"精确图注 {i}", alt=f"替代描述 {i}")
                        for i, (spec, title) in enumerate(zip(fixtures, titles, strict=True)))
        with TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "book.txt"
            source.write_text("\n\n".join(title + "\n\n" + "此处是一段足以识别的原文。\n" * 25
                                         for title in titles), encoding="utf-8")
            declaration = root / "figure-index.json"
            declaration.write_text(json.dumps({"schema": FIGURE_INDEX_SCHEMA, "entries": [entry(figures[2])]}),
                                   encoding="utf-8")
            selection = load_figure_index(declaration)
            plain = PipelineOptions(title="标题", author="作者", correct_level=0, cover=False, font_embed="full",
                                    output_dir=str(root / "plain"))
            marked = replace(plain, output_dir=str(root / "marked"), inline_figure=InlineFigureCollection(figures),
                             figure_index=selection)
            planned = SimpleNamespace(roles_for_style=lambda *_: {}, plan=unittest.mock.Mock(return_value=FontPlan()))
            pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))
            with patch.object(FontRegistry, "load", return_value=planned):
                control = pipeline.run(str(source), plain)
                indexed = pipeline.run(str(source), marked)
                self.assertTrue(control.success, control.message)
                self.assertTrue(indexed.success, indexed.message)
                old_call, new_call = planned.plan.call_args_list
                self.assertEqual(new_call.args[0], old_call.args[0] + [
                    text for spec in figures for text in (spec.alt, spec.caption)
                ] + [FIGURE_INDEX_TITLE, FIGURE_INDEX_RETURN_LABEL])
                stale = replace(selection, entries=(replace(selection.entries[0], caption="不应进入字体计划"),))
                held = pipeline.run(str(source), replace(marked, figure_index=stale, output_dir=str(root / "held")))
                self.assertFalse(held.success)
                self.assertEqual(planned.plan.call_count, 2)
                self.assertFalse((root / "held").exists())

    def test_actual_native_three_images_two_links_one_rear_leaf(self):
        _, figs = make_fixture()
        headings = ("第一章 纸与墨", "第二章 图与文", "第三章 石与水")
        figures = tuple(replace(f, chapter_title=title) for f, title in zip(figs, headings, strict=True))
        figures = (figures[0], figures[1], replace(figures[2], chapter_title=None, after_paragraph="石阶旁的一处独有原稿段落。"))
        source_rows = [heading + "\n\n" + "原稿段落内容有自己独特的上下文，与插图保持原来的顺序。\n" * 25
                       for heading in headings]
        source_rows[2] += "石阶旁的一处独有原稿段落。\n"
        raw = "\n".join(source_rows).encode()
        with TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "book.txt"
            source.write_bytes(raw)
            manifest = root / "index.json"
            payload = {"schema": FIGURE_INDEX_SCHEMA, "entries": [entry(figures[0]), entry(figures[2])]}
            manifest.write_text(json.dumps(payload), encoding="utf-8")
            pick = load_figure_index(manifest)
            opts = PipelineOptions(title="索引证据", author="作者", correct_level=0, cover=False,
                                   font_embed="none", inline_figure=InlineFigureCollection(figures))
            paths = []
            for label, selection in (("indexed", pick), ("control", None)):
                result = AutoBookPipeline().run(str(source), replace(opts, figure_index=selection, output_dir=str(root/label)))
                self.assertTrue(result.success, result.message)
                paths.append(result.output_files["epub"])
            with ZipFile(paths[0]) as indexed, ZipFile(paths[1]) as control:
                name = "EPUB/" + FIGURE_INDEX_PATH
                self.assertEqual(indexed.namelist().count(name), 1)
                self.assertNotIn(name, control.namelist())
                package = ET.fromstring(indexed.read("EPUB/content.opf"))
                item, = [i for i in package.findall(".//{*}manifest/{*}item") if i.get("href") == FIGURE_INDEX_PATH]
                self.assertEqual([i.get("idref") for i in package.findall(".//{*}spine/{*}itemref")].count(item.get("id")), 1)
                self.assertEqual(package.findall(".//{*}spine/{*}itemref")[-1].get("idref"), item.get("id"))
                toc = ET.fromstring(indexed.read("EPUB/nav.xhtml"))
                self.assertEqual([a.get("href") for a in toc.findall(".//{*}a")].count(FIGURE_INDEX_PATH), 1)
                page = ET.fromstring(indexed.read(name))
                nav, = [n for n in page.findall(".//{*}nav") if n.get("{http://www.idpf.org/2007/ops}type") == "loi"]
                entries = nav.findall("{*}ol/{*}li")
                self.assertEqual([r.findtext("{*}a") for r in entries], [figures[0].caption, figures[2].caption])
                for i, figure in enumerate(figures):
                    chapter_name = f"EPUB/chap_{i:04d}.xhtml"
                    chapter = ET.fromstring(indexed.read(chapter_name))
                    baseline = ET.fromstring(control.read(chapter_name))
                    target = chapter.find(".//{*}figure")
                    old = baseline.find(".//{*}figure")
                    image = target.find("{*}img")
                    asset = str(PurePosixPath("EPUB") / image.get("src"))
                    self.assertEqual(indexed.read(asset), control.read(asset))
                    self.assertEqual(indexed.read(asset), figure.png)
                    self.assertEqual(image.get("alt"), figure.alt)
                    self.assertEqual(target.findtext("{*}figcaption"), figure.caption)
                    back = chapter.find(".//{*}a[@class='abf-figure-index-return']")
                    if i == 1:
                        self.assertIsNone(back)
                        self.assertEqual(indexed.read(chapter_name), control.read(chapter_name))
                    else:
                        link = entries[0 if i == 0 else 1]
                        self.assertEqual(link.find("{*}a").get("href"), PurePosixPath(chapter_name).name + "#" + target.get("id"))
                        self.assertEqual(back.get("href"), FIGURE_INDEX_PATH + "#" + link.get("id"))
                        parent = next(node for node in chapter.iter() if target in list(node))
                        self.assertIs(list(parent)[list(parent).index(target)+1], back)
                        self.assertIsNone(target.find(".//{*}a"))
                        del target.attrib["id"]
                        target.tail = back.tail
                        self.assertEqual(ET.tostring(target), ET.tostring(old))
                        parent.remove(back)
                        self.assertEqual(ET.tostring(chapter), ET.tostring(baseline))
            self.assertEqual(source.read_bytes(), raw)
            for bad_index in (replace(pick, entries=(pick.entries[0], pick.entries[0])),
                              replace(pick, entries=tuple(reversed(pick.entries)))):
                held = AutoBookPipeline().run(str(source), replace(opts, figure_index=bad_index,
                                                                  output_dir=str(root/"reject")))
                self.assertFalse(held.success)
                self.assertFalse((root/"reject").exists())
            for bad in (replace(opts, inline_figure=None), replace(opts, inline_figure=figures[0]),
                        replace(opts, vertical=True), replace(opts, llm=True), replace(opts, page_ornament="segment"),
                        replace(opts, inline_figure=InlineFigureCollection((figures[0], figures[1],
                                replace(figures[2], caption="内容已经更改"))))):
                held = AutoBookPipeline().run(str(source), replace(bad, figure_index=pick, output_dir=str(root/"reject")))
                self.assertFalse(held.success)
                self.assertFalse((root/"reject").exists())
