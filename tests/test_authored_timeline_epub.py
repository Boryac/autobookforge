from dataclasses import replace
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_timeline import load_authored_timeline
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AuthoredTimelineEpubTest(unittest.TestCase):
    def test_exact_authored_sequence_keeps_dates_opaque_and_native(self):
        guide=Path('docs/AUTHORED-TIMELINE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(k):
            return guide.split(fence+k+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            src=d/'notebook.txt'
            text=sample('text')
            src.write_text(text,encoding='utf-8')
            mf=d/'timeline.json'
            mf.write_text(sample('json'),encoding='utf-8')
            data=json.loads(sample('json'))
            spec=load_authored_timeline(mf)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(s=spec, **opts):
                return pipe.run(str(src),PipelineOptions(output_dir=str(d/'out'),cover=False,llm=False,
                    correct_level=0,font_embed='none',use_cache=False,authored_timeline=s,**opts))
            good=run()
            self.assertTrue(good.success,good.message)
            self.assertTrue(good.epub_check['ok'])
            artifact=Path(good.output_files['epub'])
            original=artifact.read_bytes()
            with ZipFile(artifact) as z:
                chapter=ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
            body=list(chapter.find(".//{*}div[@class='chapter-body']"))
            i=next(i for i,node in enumerate(body) if node.get('class')=='abf-timeline')
            self.assertTrue(body[i-1].text.strip().startswith('我们沿着'))
            self.assertTrue(body[i+1].text.strip().startswith('正文接着'))
            section=body[i]
            self.assertEqual(section.find('{*}h2').text,data['title'])
            self.assertIsNone(section.find('.//{*}time'))
            labels=section.findall(".//{*}ol/{*}li/{*}div/{*}span")
            events=section.findall(".//{*}ol/{*}li/{*}div/{*}p")
            self.assertEqual([(label.text,event.text) for label,event in zip(labels,events,strict=True)],
                             [(e['date_label'],e['event']) for e in data['events']])
            self.assertNotEqual([label.text for label in labels],sorted(label.text for label in labels))
            self.assertFalse(run(replace(spec,events=tuple(reversed(spec.events)))).success)
            self.assertFalse(run(vertical=True).success)
            self.assertFalse(run(page_ornament='segment').success)
            block='\n\n'.join((spec.title,*(s for e in spec.events for s in (e.date_label,e.event))))
            src.write_text(text+'\n\n'+block,encoding='utf-8')
            self.assertFalse(run().success)
            self.assertEqual(artifact.read_bytes(),original)
            mf.write_text('{"events":[],"events":[]}',encoding='utf-8')
            with self.assertRaisesRegex(ValueError,'Duplicate'):
                load_authored_timeline(mf)
