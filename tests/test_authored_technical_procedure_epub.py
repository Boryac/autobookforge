from dataclasses import replace
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_procedure import load_authored_procedure
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AuthoredTechnicalProcedureEpubTest(unittest.TestCase):
    def test_guide_semantics_match_source_and_avoid_default_caution(self):
        guide=Path('docs/AUTHORED-TECHNICAL-PROCEDURE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(k):
            return guide.split(fence+k+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            source=d/'grid.txt'
            text=sample('text')
            source.write_text(text,encoding='utf-8')
            manifest=d/'procedure.json'
            manifest.write_text(sample('json'),encoding='utf-8')
            data=json.loads(sample('json'))
            exact=load_authored_procedure(manifest)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(spec=exact,output='out',**opts):
                return pipe.run(str(source),PipelineOptions(output_dir=str(d/output),cover=False,llm=False,
                    correct_level=0,font_embed='none',use_cache=False,authored_procedure=spec,**opts))
            result=run()
            self.assertTrue(result.success,result.message)
            artifact=Path(result.output_files['epub'])
            original=artifact.read_bytes()
            self.assertTrue(result.epub_check['ok'])
            def chapter(path):
                with ZipFile(path) as z:
                    return ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
            body=list(chapter(artifact).find(".//{*}div[@class='chapter-body']"))
            i=next(i for i,x in enumerate(body) if x.get('class')=='abf-procedure')
            section=body[i]
            self.assertTrue(body[i-1].text.strip().startswith('教室里'))
            self.assertTrue(body[i+1].text.strip().startswith('就按'))
            self.assertEqual(section.find('{*}h2').text,data['title'])
            self.assertEqual([x.text for x in section.findall('.//{*}ul/{*}li')],data['preparation'])
            self.assertEqual([x.text for x in section.findall('.//{*}ol/{*}li')],data['steps'])
            self.assertEqual(section.find(".//{*}div[@class='abf-procedure-verification']/{*}p").text,data['verification'])
            self.assertEqual(section.find(".//{*}aside/{*}p").text,data['caution'])
            self.assertFalse(run(replace(exact,steps=tuple(reversed(exact.steps)))).success)
            self.assertFalse(run(vertical=True).success)
            self.assertFalse(run(page_ornament='segment').success)
            block='\n\n'.join((exact.title,*exact.preparation,*exact.steps,exact.verification,exact.caution))
            source.write_text(text+'\n\n'+block,encoding='utf-8')
            self.assertFalse(run().success)
            self.assertEqual(artifact.read_bytes(),original)
            source.write_text(text.replace(data['caution']+'\n\n',''),encoding='utf-8')
            no_caution=run(replace(exact,caution=None),output='no-caution')
            self.assertTrue(no_caution.success,no_caution.message)
            self.assertIsNone(chapter(no_caution.output_files['epub']).find('.//{*}aside'))
