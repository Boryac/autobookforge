from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_self_check import load_authored_self_check
from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class PracticeFolioLayoutTest(unittest.TestCase):
    def test_exercise_layout_keeps_native_reveal_and_exact_authored_answer(self):
        self.assertEqual(normalize_style('习读'),'practicefolio')
        self.assertIn({'id':'practicefolio','label':'习读（候选）','file':'practicefolio.css'},style_choices())
        guide=Path('docs/PRACTICEFOLIO-LAYOUT-CANDIDATE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(kind):
            return guide.split(fence+kind+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as temp:
            d=Path(temp)
            source=d/'study.txt'
            source.write_text(sample('text'),encoding='utf-8')
            manifest=d/'check.json'
            manifest.write_text(sample('json'),encoding='utf-8')
            selected=load_authored_self_check(manifest)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(style,output):
                return pipe.run(str(source),PipelineOptions(output_dir=str(d/output),
                    style=style,cover=False,correct_level=0,font_embed='none',use_cache=False,authored_self_check=selected))
            designed,standard=run('习读','designed'),run('literary','control')
            for result in (designed,standard):
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
            with ZipFile(designed.output_files['epub']) as proposed, ZipFile(standard.output_files['epub']) as base:
                self.assertEqual(proposed.namelist(),base.namelist())
                self.assertFalse(any(name.endswith('.js') for name in proposed.namelist()))
                for path in ('EPUB/chap_0000.xhtml','EPUB/chap_0001.xhtml','EPUB/nav.xhtml'):
                    self.assertEqual(proposed.read(path),base.read(path))
                doc=ET.fromstring(proposed.read('EPUB/chap_0000.xhtml'))
                head=doc.find('{*}head')
                for link in head.findall("{*}link[@rel='stylesheet']"):
                    head.remove(link)
                chapter=doc.find(".//*[@class='chapter-body']")
                intro,exercise,ending=list(chapter)
                self.assertEqual(intro.text,'先读完测量记录，再独立判断。')
                self.assertEqual(ending.text,'这里的普通问句没有被转换成另一道练习。')
                question, choices, reveal=list(exercise)
                self.assertEqual([el.tag.rsplit('}',1)[-1] for el in exercise],['h2','ol','details'])
                self.assertEqual(question.text,selected.question)
                self.assertEqual(question.get('id'),exercise.get('aria-labelledby'))
                self.assertEqual([li.text for li in choices],list(selected.options))
                self.assertNotIn('open',reveal.attrib)
                self.assertIsNotNone(reveal.find('{*}summary'))
                self.assertEqual([el.tail for el in reveal.findall('{*}p/{*}strong')],
                                 [selected.answer,selected.explanation])
                later=ET.fromstring(proposed.read('EPUB/chap_0001.xhtml'))
                self.assertIsNone(later.find(".//*[@class='abf-self-check']"))
                css=proposed.read('EPUB/style/main.css')
                for marker in (b'grid-template-columns: minmax(0, 3fr) minmax(0, 2fr)',b'grid-column: 1 / -1',
                               b'.abf-self-check > details > summary:focus',b'outline-offset: .18em',
                               b'.abf-self-check > details[open]',b'max-width: 34em'):
                    self.assertTrue(marker in css,marker)
                self.assertNotIn(b'.abf-self-check > details[open]',base.read('EPUB/style/main.css'))
