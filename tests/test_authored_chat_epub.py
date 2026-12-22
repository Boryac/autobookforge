from dataclasses import replace
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_chat import load_authored_chat
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AuthoredChatEpubTest(unittest.TestCase):
    def test_production_epub_keeps_exact_live_sender_message_order_and_ordinary_quotes(self):
        g=Path('docs/AUTHORED-CHAT-BUBBLES.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(k):
            return g.split(fence+k+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            src=d/'chat.txt'
            text=sample('text')
            src.write_text(text,encoding='utf-8')
            mf=d/'chat.json'
            mf.write_text(sample('json'),encoding='utf-8')
            data=json.loads(sample('json'))
            spec=load_authored_chat(mf)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(selection=spec,**opts):
                return pipe.run(str(src),PipelineOptions(output_dir=str(d/'out'),cover=False,llm=False,
                    correct_level=0,font_embed='none',use_cache=False,authored_chat=selection,**opts))
            result=run()
            self.assertTrue(result.success,result.message)
            self.assertTrue(result.epub_check['ok'])
            file=Path(result.output_files['epub'])
            frozen=file.read_bytes()
            with ZipFile(file) as z:
                chapter=ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
                self.assertIn(b'border-radius',z.read('EPUB/style/main.css'))
            body=list(chapter.find(".//{*}div[@class='chapter-body']"))
            i=next(i for i,p in enumerate(body) if p.get('class')=='abf-chat')
            self.assertTrue(body[i-1].text.strip().startswith('“要走了吗？”'))
            self.assertTrue(body[i+1].text.strip().startswith('“桥口很滑。”'))
            self.assertEqual(body[i].get('role'),'list')
            self.assertEqual([(t.get('class'),t.find('.//{*}strong').text,t.find(".//{*}p[@class='abf-chat-message']").text)
                              for t in body[i]], [('abf-chat-'+t['side'],t['speaker'],t['message']) for t in data['turns']])
            first=spec.turns[0]
            self.assertFalse(run(replace(spec,turns=(replace(first,side='center'),*spec.turns[1:]))).success)
            self.assertFalse(run(replace(spec,turns=tuple(reversed(spec.turns)))).success)
            self.assertFalse(run(vertical=True).success)
            self.assertFalse(run(page_ornament='segment').success)
            block='\n\n'.join(x for t in spec.turns for x in (t.speaker,t.message))
            src.write_text(text+'\n\n'+block,encoding='utf-8')
            self.assertFalse(run().success)
            self.assertEqual(file.read_bytes(),frozen)
