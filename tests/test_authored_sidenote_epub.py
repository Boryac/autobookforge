from dataclasses import replace
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_sidenote import load_authored_sidenote
from autobookforge.core.scholarly_note import ScholarlyNote
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AuthoredSidenoteEpubTest(unittest.TestCase):
    def test_authored_margin_note_is_adjacent_with_exact_links_and_no_stale_write(self):
        guide=Path('docs/AUTHORED-SIDENOTE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(k):
            return guide.split(fence+k+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            src=d/'observations.txt'
            text=sample('text')
            src.write_text(text,encoding='utf-8')
            manifest=d/'sidenote.json'
            manifest.write_text(sample('json'),encoding='utf-8')
            raw=json.loads(sample('json'))
            selected=load_authored_sidenote(manifest)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(spec=selected,**opts):
                return pipe.run(str(src),PipelineOptions(output_dir=str(d/'out'),cover=False,llm=False,
                    correct_level=0,font_embed='none',use_cache=False,authored_sidenote=spec,**opts))
            result=run()
            self.assertTrue(result.success,result.message)
            self.assertTrue(result.epub_check['ok'])
            artifact=Path(result.output_files['epub'])
            exact=artifact.read_bytes()
            with ZipFile(artifact) as z:
                chapter=ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
                css=z.read('EPUB/style/main.css').decode()
                self.assertIn('.abf-sidenote { display: grid; grid-template-columns: minmax(0, 3fr) minmax(0, 1fr)',css)
            body=list(chapter.find(".//{*}div[@class='chapter-body']"))
            i=next(i for i,node in enumerate(body) if node.get('class')=='abf-sidenote')
            self.assertTrue(body[i-1].text.strip().startswith('昨天的雨'))
            self.assertTrue(body[i+1].text.strip().startswith('翻到日记'))
            a,note=body[i]
            self.assertEqual(a.tag.split('}')[-1],'p')
            self.assertEqual(note.tag.split('}')[-1],'aside')
            self.assertEqual(note.get('role'),'note')
            self.assertEqual(a.text.strip(),raw['paragraph'])
            self.assertEqual(note[1].text,raw['note'])
            link=a.find('.//{*}a')
            self.assertEqual(link.get('href'),'#'+note.get('id'))
            self.assertEqual(note.find('.//{*}a').get('href'),'#'+link.get('id'))
            self.assertEqual(note.get('aria-labelledby'),note.find('.//{*}strong').get('id'))
            self.assertFalse(run(replace(selected,note='猜出的旁注。')).success)
            self.assertFalse(run(scholarly_note=ScholarlyNote(0,raw['paragraph'],'1','Not allowed with sidenote.')).success)
            self.assertFalse(run(vertical=True).success)
            src.write_text(text.replace(raw['note'],'中间插入一行。\n\n'+raw['note']),encoding='utf-8')
            self.assertFalse(run().success)
            src.write_text(text+'\n\n'+raw['paragraph']+'\n\n'+raw['note'],encoding='utf-8')
            self.assertFalse(run().success)
            self.assertEqual(artifact.read_bytes(),exact)
