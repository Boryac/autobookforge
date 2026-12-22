import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_composition import load_authored_composition
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AuthoredCompositionEpubTest(unittest.TestCase):
    def test_three_exact_structures_in_same_book_and_rejects_ambiguity(self):
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            source=d/'book.txt'
            plan=d/'design.json'
            records=[]
            manuscript=[]
            expected=[]
            for i,(key,kind,filename,marker) in enumerate((
                ('LETTER','letter','letter.json','abf-letter'),
                ('CHAT-BUBBLES','chat','chat.json','abf-chat'),
                ('TIMELINE','timeline','timeline.json','abf-timeline'))):
                docs=Path(f'docs/AUTHORED-{key}.md').read_text(encoding='utf-8')
                fence=chr(96)*3
                def section(name):
                    return docs.split(fence+name+'\n',1)[1].split('\n'+fence,1)[0]
                body=section('text').split('第一章',1)[1].split('\n',1)[1].strip()
                title=('第一章 书信','第二章 夜谈','第三章 纪事')[i]
                payload=json.loads(section('json'))
                payload['chapter_index']=i
                (d/filename).write_text(json.dumps(payload,ensure_ascii=False),encoding='utf-8')
                records.append(dict(kind=kind,chapter_title=title,selection=filename))
                manuscript.append(title+'\n\n'+body)
                if kind=='letter':
                    rows=[payload['date'],payload['salutation'],*payload['paragraphs'],payload['signoff']]
                elif kind=='chat':
                    rows=[x for turn in payload['turns'] for x in (turn['speaker'],turn['message'])]
                else:
                    rows=[payload['title'],*[x for event in payload['events'] for x in (event['date_label'],event['event'])]]
                expected.append((title,marker,rows))
            source_text='\n\n'.join([*manuscript,'第四章 归途\n\n这里是普通正文，排版没有另外指定。'])
            source.write_text(source_text,encoding='utf-8')
            def load(rows):
                plan.write_text(json.dumps(dict(schema='autobookforge.authored-composition.v1', placements=rows),
                                           ensure_ascii=False),encoding='utf-8')
                return load_authored_composition(plan)

            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(composition, destination='out', **opts):
                return pipe.run(str(source),PipelineOptions(output_dir=str(d/destination),cover=False,
                    correct_level=0,font_embed='none',use_cache=False,authored_composition=composition,**opts))
            selected=load(list(reversed(records)))
            with patch.object(pipe,'_setup_runner',side_effect=AssertionError('Composition must stay offline')):
                result=run(selected)
                self.assertTrue(result.success,result.message)
                self.assertFalse(run(selected,llm=True).success)
            self.assertTrue(result.epub_check['ok'])
            artifact=Path(result.output_files['epub'])
            frozen=artifact.read_bytes()
            with ZipFile(artifact) as z:
                for i,(title,marker,rows) in enumerate(expected):
                    chapter=ET.fromstring(z.read(f'EPUB/chap_{i:04d}.xhtml'))
                    self.assertEqual(chapter.find('.//{*}h1').text,title)
                    block=chapter.find(f".//*[@class='{marker}']")
                    tags={'h2','p','strong','span'}
                    self.assertEqual([node.text for node in block.iter() if node.tag.rsplit('}',1)[-1] in tags
                                     and node.text and node.text.strip()],rows)
                plain=z.read('EPUB/chap_0003.xhtml')
                css=z.read('EPUB/style/main.css')
                for _,marker,_ in expected:
                    self.assertNotIn(marker.encode(),plain)
                    self.assertIn(marker.encode(),css)
            for refused in ([records[0], {**records[0], 'chapter_title':'重复'}],
                            [records[0], {**records[1], 'selection':'../chat.json'}],
                            [records[0], {**records[1], 'kind':'unknown'}]):
                with self.assertRaises(ValueError):
                    load(refused)
            self.assertFalse(run(load([records[0],{**records[1],'chapter_title':'过期'}]),'held').success)
            self.assertFalse((d/'held').exists())
            self.assertFalse(run(selected,vertical=True).success)
            self.assertFalse(run(selected,page_ornament='segment').success)
            self.assertFalse(run(selected,authored_chat=selected.placements[1].selection).success)
            source.write_text(source_text.replace(expected[1][2][1],'旧清单没有这句。'),encoding='utf-8')
            self.assertFalse(run(selected).success)
            self.assertEqual(artifact.read_bytes(),frozen)
