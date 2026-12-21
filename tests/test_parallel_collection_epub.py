from dataclasses import asdict
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import build_epub
from autobookforge.core.parallel_text import ParallelText
from autobookforge.core.parallel_text_manifest import load_parallel_text
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class ParallelCollectionTest(unittest.TestCase):
    def test_shuffled_manifest_preserves_authored_chapter_and_paragraph_order(self):
        pairs = (
            ParallelText(0, "旧信没有署名。", "لم تحمل الرسالة توقيعًا.", "zh-Hans", "ar", "ltr", "rtl"),
            ParallelText(0, "院门还开着。", "The gate was open.", "zh-Hans", "en", "ltr", "ltr"),
            ParallelText(1, "校对时保留原页。", "La page originale est conservée.", "zh-Hans", "fr", "ltr", "ltr"),
        )
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "letters.txt"
            manifest = root / "pairs.json"
            source.write_text("档案选读\n\n第一章 来信\n\n" + "\n\n".join(
                (pairs[0].source, pairs[0].translation, "这里是未选正文。", pairs[1].source, pairs[1].translation,
                 "第二章 查档", pairs[2].source, pairs[2].translation)), encoding="utf-8")
            manifest.write_text(json.dumps({"pairs": [asdict(p) for p in reversed(pairs)]}), encoding="utf-8")
            result = AutoBookPipeline(cache_dir=str(root / "cache")).run(str(source), PipelineOptions(
                output_dir=str(root / "out"), parallel_text=load_parallel_text(manifest),
                correct_level=0, cover=False, use_cache=False, llm=False, font_embed="none",
            ))
            self.assertTrue(result.success, result.message)
            with ZipFile(result.output_files["epub"]) as archive:
                actual = []
                for i in (0, 1):
                    chapter = ET.fromstring(archive.read(f"EPUB/chap_{i:04d}.xhtml"))
                    body = chapter.find(".//{*}div[@class='chapter-body']")
                    self.assertEqual(len(body.findall("{*}div[@class='parallel-text']")), 2-i)
                    for group in body.findall("{*}div[@class='parallel-text']"):
                        actual.append(tuple(elem.text for elem in group))
                    if i == 0:
                        self.assertEqual(body[1].text, "这里是未选正文。")
            self.assertEqual(actual, [(pair.source, pair.translation) for pair in pairs])

    def test_overlaps_count_and_stale_pairs_never_write_artifacts(self):
        first = ParallelText(0, "甲。", "乙。", "zh", "zh", "ltr", "ltr")
        second = ParallelText(0, "乙。", "丙。", "zh", "zh", "ltr", "ltr")
        stale = ParallelText(0, "乙。", "丁。", "zh", "zh", "ltr", "ltr")
        book = BookSplit("题名", [Chapter(0, "来信", "甲。\n乙。\n丙。")])
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            manifest = root / "pairs.json"
            out = root / "absent" / "parallel.epub"
            for pairs in ((first, second), (first, first), (first, stale), (), (first,) * 17):
                with self.subTest(n=len(pairs), sample=pairs[:2]):
                    manifest.write_text(json.dumps({"pairs": [asdict(p) for p in pairs]}), encoding="utf-8")
                    with self.assertRaises(ValueError):
                        build_epub(book, str(out), parallel_text=load_parallel_text(manifest))
                    self.assertFalse(out.parent.exists())
