from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_system_panel import load_authored_system_panel
from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class LightSerialLayoutTest(unittest.TestCase):
    def test_authored_panel_and_silent_narrative_use_distinct_measures_without_markup_change(self):
        self.assertEqual(normalize_style('轻文'),'lightserial')
        self.assertIn({'id':'lightserial','label':'轻文（候选）','file':'lightserial.css'},style_choices())
        guide=Path('docs/LIGHTSERIAL-LAYOUT-CANDIDATE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(kind):
            return guide.split(fence+kind+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as temp:
            d=Path(temp)
            source=d/'evening.txt'
            source.write_text(sample('text'),encoding='utf-8')
            manifest=d/'panel.json'
            manifest.write_text(sample('json'),encoding='utf-8')
            spec=load_authored_system_panel(manifest)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(style, folder, panel):
                return pipe.run(str(source),PipelineOptions(output_dir=str(d/folder),style=style,cover=False,
                    correct_level=0,font_embed='none',use_cache=False,authored_system_panel=panel))
            reading=run('轻文','reading',spec)
            baseline=run('literary','control',spec)
            prose=run('lightserial','unselected',None)
            for result in (reading,baseline,prose):
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
            with ZipFile(reading.output_files['epub']) as styled, ZipFile(baseline.output_files['epub']) as control:
                self.assertEqual(styled.namelist(),control.namelist())
                for member in ('EPUB/chap_0000.xhtml','EPUB/chap_0001.xhtml','EPUB/nav.xhtml'):
                    self.assertEqual(styled.read(member),control.read(member))
                chapter=ET.fromstring(styled.read('EPUB/chap_0000.xhtml'))
                head=chapter.find('{*}head')
                for link in head.findall("{*}link[@rel='stylesheet']"):
                    head.remove(link)
                body=chapter.find(".//*[@class='chapter-body']")
                ordinary,section,after=list(body)
                self.assertEqual(ordinary.text,'她开玩笑说：“【系统】可没有替我值夜班。”')
                self.assertEqual(after.text,'她把手稿翻到背面，接着写下今天的见闻。')
                h2=section.find('{*}h2')
                self.assertEqual(section.get('aria-labelledby'),h2.get('id'))
                self.assertEqual(h2.text,spec.title)
                self.assertEqual([p.text for p in section.findall('{*}div/{*}p')],list(spec.rows))
                css=styled.read('EPUB/style/main.css')
                for marker in (b'max-width: 34em',b'grid-template-columns: minmax(0, 1fr) minmax(0, 36em) minmax(0, 1fr)',
                               b'grid-column: 1 / -1',b'@media screen and (min-width: 48em)',
                               b'color: CanvasText',b'.abf-system-panel > h2'):
                    self.assertTrue(marker in css,marker)
                self.assertNotIn(b'grid-column: 1 / -1',control.read('EPUB/style/main.css'))
                self.assertNotIn(b'animation:',css)
            with ZipFile(prose.output_files['epub']) as archive:
                chapter=archive.read('EPUB/chap_0000.xhtml')
                self.assertIn(spec.title.encode(),chapter)
                self.assertNotIn(b'abf-system-panel',chapter)
