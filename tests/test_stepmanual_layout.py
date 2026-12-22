from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_procedure import load_authored_procedure
from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class StepManualLayoutTest(unittest.TestCase):
    def test_registered_manual_packages_native_bands_and_retains_ordinary_contrast(self):
        self.assertEqual(normalize_style('工序'),'stepmanual')
        self.assertIn({'id':'stepmanual','label':'工序（候选）','file':'stepmanual.css'},style_choices())
        guide=Path('docs/STEPMANUAL-LAYOUT-CANDIDATE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(name):
            return guide.split(fence+name+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as temp:
            d=Path(temp)
            manuscript=d/'paper-guide.txt'
            manuscript.write_text(sample('text'),encoding='utf-8')
            manifest=d/'procedure.json'
            manifest.write_text(sample('json'),encoding='utf-8')
            selected=load_authored_procedure(manifest)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def export(style):
                return pipe.run(str(manuscript),PipelineOptions(output_dir=str(d/style),style=style,cover=False,
                    correct_level=0,font_embed='none',use_cache=False,authored_procedure=selected))
            manual, standard = export('工序'), export('literary')
            for result in (manual,standard):
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
            with ZipFile(manual.output_files['epub']) as customized, ZipFile(standard.output_files['epub']) as legacy:
                page=customized.read('EPUB/chap_0000.xhtml')
                self.assertEqual(page,legacy.read('EPUB/chap_0000.xhtml'))
                css=customized.read('EPUB/style/main.css')
                self.assertIn(b'grid-template-columns: minmax(6em, 1fr) minmax(0, 4fr)',css)
                self.assertIn(b'@media screen and (min-width: 42em)',css)
                self.assertIn(b'.abf-procedure-steps ol > li::marker',css)
                self.assertNotIn(b'grid-template-columns: minmax(6em, 1fr) minmax(0, 4fr)',
                                 legacy.read('EPUB/style/main.css'))
            article=ET.fromstring(page)
            self.assertEqual(article.find('.//{*}h1').text,'第一章 纸样记录')
            body=article.find(".//*[@class='chapter-body']")
            before,procedure,after=list(body)
            self.assertEqual(before.text,'先说明材料和检验标准。')
            self.assertEqual(after.text,'最后把样纸留档，用于比较不同纸张。')
            task,preparation,steps,verification,caution=list(procedure)
            self.assertEqual(task.text,selected.title)
            self.assertEqual([el.text for el in preparation.findall('{*}ul/{*}li')],list(selected.preparation))
            self.assertEqual([el.text for el in steps.findall('{*}ol/{*}li')],list(selected.steps))
            self.assertEqual(verification.findtext('{*}p'),selected.verification)
            self.assertEqual(caution.findtext('{*}p'),selected.caution)
