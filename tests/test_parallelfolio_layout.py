import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.core.parallel_text_manifest import load_parallel_text
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class ParallelFolioLayoutTest(unittest.TestCase):
    def test_study_spread_is_style_only_with_reversed_source_direction(self):
        self.assertEqual(normalize_style('译读'),'parallelfolio')
        self.assertIn({'id':'parallelfolio','label':'译读（候选）','file':'parallelfolio.css'},style_choices())
        guide=Path('docs/PARALLELFOLIO-LAYOUT-CANDIDATE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(kind):
            return guide.split(fence+kind+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as temp:
            d=Path(temp)
            source=d/'study.txt'
            payload=json.loads(sample('json'))
            original=payload['pairs'][0]['translation']
            long_translation=original+' '+('ناقشنا ترتيب الصفحات في المكتبة القريبة من مكان القراءة. '*20).strip()
            payload['pairs'][0]['translation']=long_translation
            source.write_text(sample('text').replace(original,long_translation),encoding='utf-8')
            manifest=d/'pairs.json'
            manifest.write_text(json.dumps(payload,ensure_ascii=False),encoding='utf-8')
            pairs=load_parallel_text(manifest)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(style):
                return pipe.run(str(source),PipelineOptions(output_dir=str(d/style),style=style,cover=False,
                    correct_level=0,font_embed='none',use_cache=False,parallel_text=pairs))
            study, standard=run('译读'),run('literary')
            for result in (study,standard):
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
            with ZipFile(study.output_files['epub']) as styled, ZipFile(standard.output_files['epub']) as baseline:
                self.assertEqual(styled.namelist(),baseline.namelist())
                self.assertEqual(styled.read('EPUB/nav.xhtml'),baseline.read('EPUB/nav.xhtml'))
                for i,pair in enumerate(pairs):
                    member=f'EPUB/chap_{i:04d}.xhtml'
                    self.assertEqual(styled.read(member),baseline.read(member))
                    doc=ET.fromstring(styled.read(member))
                    head=doc.find('{*}head')
                    for link in head.findall("{*}link[@rel='stylesheet']"):
                        head.remove(link)
                    self.assertFalse(head.findall("{*}link[@rel='stylesheet']"))
                    article=doc.find(".//*[@class='abf-parallel']")
                    self.assertIsNotNone(article.find('{*}h1'))
                    body=article.find(".//*[@class='chapter-body']")
                    before,unit,after=list(body)
                    self.assertTrue(before.tag.endswith('}p') and after.tag.endswith('}p'))
                    self.assertEqual(unit.get('dir'),pair.source_dir)
                    source_node,translation_node=list(unit)
                    for elem,role,text,lang,direction in ((source_node,'source',pair.source,pair.source_lang,pair.source_dir),
                        (translation_node,'translation',pair.translation,pair.translation_lang,pair.translation_dir)):
                        self.assertEqual(elem.tag.rsplit('}',1)[-1],'p')
                        self.assertEqual((elem.get('class'),elem.text),(f'parallel-{role}',text))
                        self.assertEqual((elem.get('lang'),elem.get('{http://www.w3.org/XML/1998/namespace}lang'),
                                          elem.get('dir')),(lang,lang,direction))
                css=styled.read('EPUB/style/main.css')
                for marker in (b'max-width: 55rem',b'max-width: 36em',b'display: block',
                               b'min-width: 48em',b'grid-template-columns: minmax(0, 3fr) minmax(0, 2fr)',
                               b'overflow-wrap: anywhere'):
                    self.assertIn(marker,css)
                self.assertTrue(b'text-align: left;\n  text-align: start;' in css,'physical LTR fallback missing')
                self.assertTrue(b'.parallel-text > p[dir="rtl"] {\n  text-align: right;\n  text-align: start;' in css,
                                "physical RTL fallback missing")
                self.assertNotIn(b'grid-template-columns: minmax(0, 3fr) minmax(0, 2fr)',
                                 baseline.read('EPUB/style/main.css'))
