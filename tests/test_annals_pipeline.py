import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.annals_manifest import load_annal_record
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AnnalsPipelineTest(unittest.TestCase):
    def test_pipeline_exports_authored_roles_and_fails_closed(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "annals.txt"
            manifest = root / "annals.json"
            source.write_text("东堤纪事\n\n第一章 巡堤\n\n二月初四\n\n东堤更换了木尺。\n\n按：旧尺不得折算。\n", encoding="utf-8")
            data = dict(chapter_index=0, date="二月初四", record="东堤更换了木尺。", editorial_note="按：旧尺不得折算。")
            manifest.write_text(json.dumps(data), encoding="utf-8")
            pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))

            def run(out, formats=None):
                return pipeline.run(str(source), PipelineOptions(
                    annal_record=load_annal_record(manifest), output_dir=str(out),
                    formats=formats or ["epub"], correct_level=0, cover=False, font_embed="none",
                    llm=False, use_cache=False,
                ))

            out = root / "out"
            ok = run(out)
            self.assertTrue(ok.success, ok.message)
            archive_path = next(out.glob("*.epub"))
            frozen = archive_path.read_bytes()
            with ZipFile(archive_path) as archive:
                chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
            fields = list(chapter.find(".//{*}article[@class='annal-entry']"))
            self.assertEqual([field.text for field in fields], [data[k] for k in ("date", "record", "editorial_note")])
            derivative = run(root / "rejected", ["epub", "mobi"])
            self.assertFalse(derivative.success)
            self.assertFalse((root / "rejected").exists())
            manifest.write_text(json.dumps(data | {"record": "过期内容。"}), encoding="utf-8")
            stale = run(out)
            self.assertFalse(stale.success)
            self.assertEqual(archive_path.read_bytes(), frozen)
            manifest.write_text('{"date":"一月","date":"二月"}', encoding="utf-8")
            with self.assertRaises(ValueError):
                run(root / "rejected")
            self.assertFalse((root / "rejected").exists())
