import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.scholarly_note_manifest import load_scholarly_note
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class ScholarlyNoteTest(unittest.TestCase):
    def test_actual_epub_exact_reciprocal_links_and_no_stale_writes(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "gate.txt"
            manifest = root / "note.json"
            data = dict(chapter_index=0, paragraph="旧簿载东门木尺一具。", label="〔一〕",
                        note="据虚构的交接簿，木尺记入清册但未校准。")
            text = "东门札记\n\n第一章 查验\n\n" + data["paragraph"] + "\n\n字样〔一〕是原稿普通字符。\n"
            source.write_text(text, encoding="utf-8")
            manifest.write_text(json.dumps(data), encoding="utf-8")
            pipeline = AutoBookPipeline(cache_dir=str(root / "cache"))

            def run(out, **kw):
                return pipeline.run(str(source), PipelineOptions(
                    output_dir=str(out), scholarly_note=load_scholarly_note(manifest), style="guoxue",
                    cover=False, llm=False, correct_level=0, font_embed="none", use_cache=False, **kw,
                ))

            out = root / "output"
            result = run(out)
            self.assertTrue(result.success, result.message)
            archive_file = Path(result.output_files["epub"])
            original = archive_file.read_bytes()
            with ZipFile(archive_file) as archive:
                xml = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
            epubtype = "{http://www.idpf.org/2007/ops}type"
            body = list(xml.find(".//{*}div[@class='chapter-body']"))
            anchor = next(node for node in body if (node.text or "").startswith(data["paragraph"]))
            forward = anchor.find(".//{*}a")
            note = body[-1]
            back = note.find(".//{*}a")
            self.assertEqual(forward.get(epubtype), "noteref")
            self.assertEqual(forward.text, data["label"])
            self.assertEqual(note.get(epubtype), "footnote")
            self.assertEqual(forward.get("href"), "#" + note.get("id"))
            self.assertEqual(back.get("href"), "#" + forward.get("id"))
            self.assertIn(data["note"], "".join(note.itertext()))
            self.assertEqual(body[-2].text, "字样〔一〕是原稿普通字符。")
            self.assertIsNone(body[-2].find(".//{*}a"))
            self.assertFalse(run(root / "reject", formats=["epub", "mobi"]).success)
            self.assertTrue(run(root / "reject", dry_run=True).success)
            self.assertFalse((root / "reject").exists())
            source.write_text(text + "\n" + data["paragraph"] + "\n", encoding="utf-8")
            self.assertFalse(run(out).success)
            self.assertEqual(archive_file.read_bytes(), original)
            source.write_text(text.replace(data["paragraph"], "旧簿现已改订。"), encoding="utf-8")
            self.assertFalse(run(out).success)
            self.assertEqual(archive_file.read_bytes(), original)
