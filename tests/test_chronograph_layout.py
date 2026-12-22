from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_timeline import load_authored_timeline
from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class ChronographLayoutTest(unittest.TestCase):
    def test_native_ordered_biography_keeps_literal_dates_and_prose_under_axis_style(self):
        self.assertEqual(normalize_style('年谱'),'chronograph')
        self.assertIn({'id':'chronograph','label':'年谱（候选）','file':'chronograph.css'},style_choices())
        guide=Path('docs/CHRONOGRAPH-LAYOUT-CANDIDATE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(kind):
            return guide.split(fence+kind+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as temp:
            d=Path(temp)
            manuscript=d/'record.txt'
            manuscript.write_text(sample('text'),encoding='utf-8')
            manifest=d/'timeline.json'
            manifest.write_text(sample('json'),encoding='utf-8')
            timeline=load_authored_timeline(manifest)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(style):
                return pipe.run(str(manuscript),PipelineOptions(output_dir=str(d/style),style=style,
                    authored_timeline=timeline,cover=False,correct_level=0,font_embed='none',use_cache=False))
            chronology,base=run('年谱'),run('literary')
            for result in (chronology,base):
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
            with ZipFile(chronology.output_files['epub']) as pro, ZipFile(base.output_files['epub']) as ordinary:
                self.assertEqual(pro.namelist(),ordinary.namelist())
                for name in ('EPUB/chap_0000.xhtml','EPUB/chap_0001.xhtml','EPUB/nav.xhtml'):
                    self.assertEqual(pro.read(name),ordinary.read(name))
                doc=ET.fromstring(pro.read('EPUB/chap_0000.xhtml'))
                head=doc.find('{*}head')
                for link in head.findall("{*}link[@rel='stylesheet']"):
                    head.remove(link)
                before,section,after=list(doc.find(".//*[@class='chapter-body']"))
                self.assertEqual(before.text,'传记作者先交代主人公怎样保存这些记录。')
                self.assertEqual(after.text,'其后的事件没有留档，这里不据此补写。')
                h2=section.find('{*}h2')
                self.assertEqual(h2.text,timeline.title)
                self.assertEqual(h2.get('id'),section.get('aria-labelledby'))
                events=section.find('{*}ol')
                self.assertEqual([el.tag.rsplit('}',1)[-1] for el in events],['li']*len(timeline.events))
                self.assertEqual([(el.findtext('.//{*}span'),el.findtext('.//{*}p')) for el in events],
                                 [(item.date_label,item.event) for item in timeline.events])
                self.assertIsNone(section.find('.//{*}time'))
                css=pro.read('EPUB/style/main.css')
                for marker in (b'max-width: 35em',b'@media screen and (min-width: 49em)',
                               b'.abf-timeline > ol::before',b'inline-size: calc(50% - 1.35em)',
                               b'li:nth-child(even)',b'.abf-timeline .abf-timeline-pair { display: block;'):
                    self.assertTrue(marker in css,marker)
                self.assertNotIn(b'.abf-timeline > ol::before',ordinary.read('EPUB/style/main.css'))
                later=ET.fromstring(pro.read('EPUB/chap_0001.xhtml'))
                self.assertIsNone(later.find(".//*[@class='abf-timeline']"))
