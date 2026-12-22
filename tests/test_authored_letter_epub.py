from dataclasses import replace
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_letter import load_authored_letter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AuthoredLetterTest(unittest.TestCase):
    def test_exact_native_letter_and_failure_before_output(self):
        with TemporaryDirectory() as temp:
            root = Path(temp)
            source = root / 'letters.txt'
            manifest = root / 'letter.json'
            payload = dict(chapter_index=0, date='暮春十一日', salutation='敬爱的老师：',
                           paragraphs=['我们沿着纸桥向南走。', '雨停了，石阶上有一片微光。'],
                           signoff='学生小林敬上')
            manifest.write_text(json.dumps(payload, ensure_ascii=False), encoding='utf-8')
            spec = load_authored_letter(manifest)
            rows = [spec.date, spec.salutation, *spec.paragraphs, spec.signoff]
            text = '\n\n'.join(['第一章 来信', '我拆开信封。', *rows, '我把信收好了。'])
            source.write_text(text, encoding='utf-8')
            pipeline = AutoBookPipeline(cache_dir=str(root / 'cache'))
            def export(selection=spec, output='out', **opts):
                return pipeline.run(str(source), PipelineOptions(output_dir=str(root / output),
                    cover=False, correct_level=0, font_embed='none', use_cache=False,
                    authored_letter=selection, **opts))
            result = export()
            self.assertTrue(result.success, result.message)
            self.assertTrue(result.epub_check['ok'])
            artifact = Path(result.output_files['epub'])
            previous = artifact.read_bytes()
            with ZipFile(artifact) as archive:
                doc = ET.fromstring(archive.read('EPUB/chap_0000.xhtml'))
                css = b''.join(archive.read(i) for i in archive.namelist() if i.endswith('.css'))
            letter = doc.find(".//{*}section[@class='abf-letter']")
            self.assertEqual([p.text for p in letter.findall('.//{*}p')], rows)
            self.assertEqual(letter.find('{*}div').get('class'), 'abf-letter-body')
            self.assertIn(b'max-inline-size: 36em', css)
            body = doc.find(".//{*}div[@class='chapter-body']")
            siblings = list(body)
            pos = siblings.index(letter)
            self.assertIn('我拆开信封。', ''.join(siblings[pos-1].itertext()))
            self.assertIn('我把信收好了。', ''.join(siblings[pos+1].itertext()))
            self.assertFalse(export(replace(spec, date='暮春十二日')).success)
            self.assertFalse(export(replace(spec, chapter_index=9)).success)
            self.assertFalse(export(vertical=True).success)
            self.assertFalse(export(llm=True).success)
            source.write_text(text+'\n\n'+'\n'.join(rows), encoding='utf-8')
            self.assertFalse(export().success)
            self.assertEqual(artifact.read_bytes(), previous)
            source.write_text(text, encoding='utf-8')
            legacy = export(None, 'plain')
            self.assertTrue(legacy.success, legacy.message)
            with ZipFile(legacy.output_files['epub']) as archive:
                self.assertNotIn(b'abf-letter', archive.read('EPUB/chap_0000.xhtml'))

            for patch in ({'paragraphs': []}, {'paragraphs': ['x']*5}, {'chapter_index': True}):
                manifest.write_text(json.dumps({**payload, **patch}), encoding='utf-8')
                with self.assertRaises(ValueError):
                    load_authored_letter(manifest)
