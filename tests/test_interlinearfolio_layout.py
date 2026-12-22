import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.core.parallel_text_manifest import load_parallel_text
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class InterlinearFolioLayoutTest(unittest.TestCase):
    def test_stacked_candidate_preserves_both_direction_pairs_in_actual_epub(self):
        guide = Path('docs/PARALLELFOLIO-LAYOUT-CANDIDATE.md').read_text(encoding='utf-8')
        def sample(kind):
            return guide.split(f'```{kind}\n', 1)[1].split('\n```', 1)[0]

        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            source, manifest = d / 'study.txt', d / 'pairs.json'
            payload = json.loads(sample('json'))
            first = payload['pairs'][0]
            original = first['translation']
            first['translation'] = ' '.join([original] * 14)
            source.write_text(sample('text').replace(original, first['translation']), encoding='utf-8')
            manifest.write_text(json.dumps(payload, ensure_ascii=False), encoding='utf-8')
            pairs = load_parallel_text(manifest)
            pipe = AutoBookPipeline(cache_dir=str(d / 'cache'))

            def run(style):
                result = pipe.run(str(source), PipelineOptions(output_dir=str(d / style), style=style,
                                  cover=False, correct_level=0, font_embed='none', use_cache=False,
                                  parallel_text=pairs))
                self.assertTrue(result.success, result.message)
                self.assertTrue(result.epub_check['ok'])
                return result.output_files['epub']

            self.assertEqual(normalize_style('\u884c\u8bd1\u7b3a'), 'interlinearfolio')
            self.assertIn({'id': 'interlinearfolio', 'label': '\u884c\u8bd1\u7b3a\uff08\u5019\u9009\uff09',
                           'file': 'interlinearfolio.css'}, style_choices())
            candidate = run('interlinearfolio')
            control = run('parallelfolio')
            with ZipFile(candidate) as stacked, ZipFile(control) as columns:
                self.assertEqual(stacked.namelist(), columns.namelist())
                self.assertEqual(stacked.read('EPUB/nav.xhtml'), columns.read('EPUB/nav.xhtml'))
                for i, pair in enumerate(pairs):
                    member = f'EPUB/chap_{i:04d}.xhtml'
                    self.assertEqual(stacked.read(member), columns.read(member))
                    doc = ET.fromstring(stacked.read(member))
                    head = doc.find('{*}head')
                    for link in head.findall("{*}link[@rel='stylesheet']"):
                        head.remove(link)
                    before, unit, after = list(doc.find(".//*[@class='chapter-body']"))
                    self.assertTrue(before.tag.endswith('}p') and after.tag.endswith('}p'))
                    self.assertEqual(unit.get('dir'), pair.source_dir)
                    self.assertEqual([(e.get('class'), e.text, e.get('lang'), e.get('dir')) for e in unit], [
                        ('parallel-source', pair.source, pair.source_lang, pair.source_dir),
                        ('parallel-translation', pair.translation, pair.translation_lang, pair.translation_dir),
                    ])
                css = stacked.read('EPUB/style/main.css')
                self.assertIn(b'.abf-parallel .chapter-body > .parallel-text {\n  display: block;', css)
                self.assertIn(b'margin-inline: 8%', css)
                self.assertIn(b'border-inline-start: thin dotted currentColor', css)
                self.assertNotIn(b'grid-template-columns: minmax(0, 3fr) minmax(0, 2fr)', css)
                self.assertIn(b'grid-template-columns: minmax(0, 3fr) minmax(0, 2fr)',
                              columns.read('EPUB/style/main.css'))
