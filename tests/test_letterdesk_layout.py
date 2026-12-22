import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_composition import load_authored_composition
from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class LetterDeskLayoutTest(unittest.TestCase):
    def test_native_correspondence_and_calendar_read_order_preserved(self):
        self.assertEqual(normalize_style('书札'),'letterdesk')
        self.assertIn({'id':'letterdesk','label':'书札（候选）','file':'letterdesk.css'},style_choices())
        docs=Path('docs/LETTERDESK-LAYOUT-CANDIDATE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def parts(kind):
            return docs.split(fence+kind+'\n')[1:]
        def sample(kind,index=0):
            return parts(kind)[index].split('\n'+fence,1)[0]
        with TemporaryDirectory() as temp:
            root=Path(temp)
            source=root/'memoir.txt'
            source.write_text(sample('text'),encoding='utf-8')
            for i,name in enumerate(('letter.json','timeline.json','design.json')):
                (root/name).write_text(sample('json',i),encoding='utf-8')
            authored=load_authored_composition(root/'design.json')
            letter=json.loads(sample('json'))
            timeline=json.loads(sample('json',1))
            pipe=AutoBookPipeline(cache_dir=str(root/'cache'))
            def run(style):
                return pipe.run(str(source),PipelineOptions(output_dir=str(root/style),style=style,
                    correct_level=0,cover=False,font_embed='none',use_cache=False,authored_composition=authored))
            proposed,ordinary=run('书札'),run('literary')
            for result in (proposed,ordinary):
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
            with ZipFile(proposed.output_files['epub']) as style, ZipFile(ordinary.output_files['epub']) as control:
                self.assertEqual(style.namelist(),control.namelist())
                for name in ('EPUB/chap_0000.xhtml','EPUB/chap_0001.xhtml','EPUB/nav.xhtml'):
                    self.assertEqual(style.read(name),control.read(name))
                def read(ch):
                    chapter=ET.fromstring(style.read(f'EPUB/chap_{ch:04d}.xhtml'))
                    head=chapter.find('{*}head')
                    for link in head.findall("{*}link[@rel='stylesheet']"):
                        head.remove(link)
                    return chapter.find(".//*[@class='chapter-body']")
                before,mail,after=list(read(0))
                self.assertEqual(before.text,'雨停以后，他拆开书匣上的信。')
                self.assertEqual(after.text,'他读完信才把旧书匣合上。')
                self.assertEqual([node.get('class') for node in mail],
                                 ['abf-letter-date','abf-letter-salutation','abf-letter-body','abf-letter-signoff'])
                self.assertEqual([p.text for p in mail.findall('.//{*}p')],
                                 [letter['date'],letter['salutation'],*letter['paragraphs'],letter['signoff']])
                before,diary,after=list(read(1))
                self.assertEqual(before.text,'他将信中的几件事按原记录抄在另一页。')
                self.assertEqual(after.text,'手札在此结束，余下的日期没有另作推断。')
                self.assertEqual(diary.findtext('{*}h2'),timeline['title'])
                series=diary.find('{*}ol')
                self.assertEqual(len(series),len(timeline['events']))
                self.assertEqual([(el.findtext('.//{*}span'),el.findtext('.//{*}p')) for el in series],
                                 [(e['date_label'],e['event']) for e in timeline['events']])
                css=style.read('EPUB/style/main.css')
                for marker in (b'grid-template-columns: minmax(5em, 1fr) minmax(0, 4fr)',
                               b'grid-row: 1 / span 2',b'grid-template-columns: minmax(0, 1fr) minmax(0, 1fr)',
                               b'.abf-timeline .abf-timeline-pair { display: block;',b'max-width: 34em'):
                    self.assertTrue(marker in css,marker)
                self.assertNotIn(b'grid-row: 1 / span 2',control.read('EPUB/style/main.css'))
