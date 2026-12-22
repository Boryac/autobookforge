from dataclasses import replace
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_self_check import load_authored_self_check
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AuthoredSelfCheckEpubTest(unittest.TestCase):
    def test_exact_native_authored_check_without_script_and_refuses_stale_source(self):
        guide=Path('docs/AUTHORED-SELF-CHECK.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(k):
            return guide.split(fence+k+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            src=d/'field-test.txt'
            text=sample('text')
            src.write_text(text,encoding='utf-8')
            mf=d/'self-check.json'
            mf.write_text(sample('json'),encoding='utf-8')
            data=json.loads(sample('json'))
            selected=load_authored_self_check(mf)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(spec=selected,**kw):
                return pipe.run(str(src),PipelineOptions(output_dir=str(d/'out'),cover=False,llm=False,
                    correct_level=0,font_embed='none',use_cache=False,authored_self_check=spec,**kw))
            result=run()
            self.assertTrue(result.success,result.message)
            self.assertTrue(result.epub_check['ok'])
            artifact=Path(result.output_files['epub'])
            preserved=artifact.read_bytes()
            with ZipFile(artifact) as z:
                self.assertFalse(any(name.endswith('.js') for name in z.namelist()))
                chapter=ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
                assert not any('scripted' in (i.get('properties') or '').split()
                               for i in ET.fromstring(z.read('EPUB/content.opf')).findall('.//{*}item'))
            body=list(chapter.find(".//{*}div[@class='chapter-body']"))
            index=next(i for i,x in enumerate(body) if x.get('class')=='abf-self-check')
            self.assertTrue(body[index-1].text.strip().startswith('看图时'))
            self.assertTrue(body[index+1].text.strip().startswith('正文接着'))
            question,choices,details=body[index]
            self.assertEqual(question.text,data['question'])
            self.assertEqual([i.text for i in choices],data['options'])
            self.assertEqual([x.tag.split('}')[-1] for x in details],['summary','p','p'])
            self.assertIn('答案已包含',details[0].text)
            self.assertNotIn('open',details.attrib)
            self.assertEqual(''.join(details[1].itertext()),'答案：'+data['answer'])
            self.assertEqual(''.join(details[2].itertext()),'解析：'+data['explanation'])
            self.assertIsNone(chapter.find('.//{*}script'))
            self.assertIsNone(chapter.find('.//{*}form'))
            self.assertFalse(run(replace(selected,answer='程序猜的答案。')).success)
            self.assertFalse(run(replace(selected,options=tuple(reversed(selected.options)))).success)
            self.assertFalse(run(vertical=True).success)
            block='\n\n'.join((selected.question,*selected.options,selected.answer,selected.explanation))
            src.write_text(text+'\n\n'+block,encoding='utf-8')
            self.assertFalse(run().success)
            self.assertEqual(artifact.read_bytes(),preserved)
