import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.parallel_text_manifest import load_parallel_text
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class ParallelPipelineTest(unittest.TestCase):
    def test_real_pipeline_and_manifest_rejects_stale_or_invalid_selection(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "letter.txt"
            manifest = root / "parallel.json"
            data = dict(chapter_index=0, source="旧信没有署名。", translation="لم تحمل الرسالة توقيعًا.",
                        source_lang="zh-Hans", translation_lang="ar", source_dir="ltr", translation_dir="rtl")
            source.write_text("一封旧信\n\n第一章 来信\n\n"+data["source"]+"\n\n"+data["translation"]+
                              "\n\n卷后说明。\n", encoding="utf-8")
            manifest.write_text(json.dumps(data), encoding="utf-8")
            out = root / "out"
            pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))

            def run(destination, **kw):
                return pipeline.run(str(source), PipelineOptions(
                    output_dir=str(destination), parallel_text=load_parallel_text(manifest),
                    correct_level=0, cover=False, llm=False, font_embed="none", use_cache=False, **kw,
                ))

            good = run(out)
            self.assertTrue(good.success, good.message)
            archive_path = Path(good.output_files["epub"])
            previous = archive_path.read_bytes()
            with ZipFile(archive_path) as archive:
                chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
            columns = list(chapter.find(".//{*}div[@class='parallel-text']"))
            self.assertEqual([node.text for node in columns], [data["source"], data["translation"]])
            self.assertEqual([node.get("dir") for node in columns], ["ltr", "rtl"])
            for options in (dict(formats=["epub", "mobi"]), dict(page_ornament="segment")):
                no = run(root / "missing", **options)
                self.assertFalse(no.success)
                self.assertFalse((root / "missing").exists())
            self.assertTrue(run(root / "dry", dry_run=True).success)
            self.assertFalse((root / "dry").exists())
            manifest.write_text(json.dumps(data | {"translation": "Changed!"}), encoding="utf-8")
            self.assertFalse(run(out).success)
            self.assertEqual(archive_path.read_bytes(), previous)
            for content in (b" " * 16385, b'{"source":"a","source":"b"}', b'{"unknown":"x"}'):
                manifest.write_bytes(content)
                with self.assertRaises(ValueError):
                    load_parallel_text(manifest)
