import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_composition import load_authored_composition
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class CompositionEditorialBlocksTest(unittest.TestCase):
    def test_four_chapters_with_reciprocal_sidenote_native_self_check_and_exact_prior_blocks(self):
        samples = (
            ('LETTER','letter','第一章 来信'),
            ('CHAT-BUBBLES','chat','第二章 夜谈'),
            ('SIDENOTE','sidenote','第三章 注释'),
            ('SELF-CHECK','self-check','第四章 自测'),
        )
        with TemporaryDirectory() as tmp:
            root=Path(tmp)
            options=[]
            payloads=[]
            body=[]
            for i,(guide,kind,title) in enumerate(samples):
                guide=Path(f'docs/AUTHORED-{guide}.md').read_text(encoding='utf-8')
                fence=chr(96)*3
                def sample(key):
                    return guide.split(fence+key+'\n',1)[1].split('\n'+fence,1)[0]
                manuscript=sample('text').split('第一章',1)[1].split('\n',1)[1].strip()
                body.append(title+'\n\n'+manuscript)
                payload=json.loads(sample('json'))
                payload['chapter_index']=i
                name=f'{kind}.json'
                (root/name).write_text(json.dumps(payload,ensure_ascii=False),encoding='utf-8')
                options.append(dict(kind=kind,selection=name,chapter_title=title))
                payloads.append(payload)

            source=root/'training.txt'
            manuscript='\n\n'.join(body)
            source.write_text(manuscript,encoding='utf-8')
            def load(rows):
                plan=root/'composition.json'
                plan.write_text(json.dumps(dict(schema='autobookforge.authored-composition.v1',placements=rows),
                                           ensure_ascii=False),encoding='utf-8')
                return load_authored_composition(plan)

            pipe=AutoBookPipeline(cache_dir=str(root/'cache'))
            def run(plan, target='out', **kwargs):
                return pipe.run(str(source),PipelineOptions(output_dir=str(root/target),cover=False,
                    correct_level=0,font_embed='none',use_cache=False,authored_composition=plan,**kwargs))
            selected=load(list(reversed(options)))
            result=run(selected)
            self.assertTrue(result.success,result.message)
            self.assertTrue(result.epub_check['ok'])
            artifact=Path(result.output_files['epub'])
            frozen=artifact.read_bytes()
            with ZipFile(artifact) as z:
                self.assertFalse(any(name.endswith('.js') for name in z.namelist()))
                css=z.read('EPUB/style/main.css')
                for i,(kind,cssname) in enumerate(zip(('letter','chat','sidenote','self-check'),
                                                       ('abf-letter','abf-chat','abf-sidenote','abf-self-check'))):
                    ch=ET.fromstring(z.read(f'EPUB/chap_{i:04d}.xhtml'))
                    self.assertEqual(ch.find('.//{*}h1').text,samples[i][2])
                    block=ch.find(f".//*[@class='{cssname}']")
                    ids=[el.get('id') for el in ch.iter() if 'id' in el.attrib]
                    self.assertEqual(len(ids),len(set(ids)))
                    self.assertIn(cssname.encode(),css)
                    exact=payloads[i]
                    if kind=='letter':
                        self.assertEqual([p.text for p in block.findall('.//{*}p')],
                            [exact['date'],exact['salutation'],*exact['paragraphs'],exact['signoff']])
                    if kind=='chat':
                        self.assertEqual([(turn.find('.//{*}strong').text,
                                          turn.find(".//{*}p[@class='abf-chat-message']").text) for turn in block],
                                         [(turn['speaker'],turn['message']) for turn in exact['turns']])
                    if kind=='sidenote':
                        paragraph, aside=list(block)
                        self.assertEqual(paragraph.text,exact['paragraph']+' ')
                        self.assertEqual(aside.get('role'),'note')
                        self.assertEqual(aside.findall('{*}p')[1].text,exact['note'])
                        reference=paragraph.find('.//{*}a')
                        link=aside.find('.//{*}a')
                        self.assertEqual(reference.get('href'),'#'+aside.get('id'))
                        self.assertEqual(link.get('href'),'#'+reference.get('id'))
                    if kind=='self-check':
                        self.assertEqual(block.find('{*}h2').text,exact['question'])
                        self.assertEqual([item.text for item in block.findall('{*}ol/{*}li')],exact['options'])
                        self.assertIsNotNone(block.find('{*}details/{*}summary'))
                        details=block.findall('{*}details/{*}p/{*}strong')
                        self.assertEqual([el.tail for el in details],[exact['answer'],exact['explanation']])
            for bad in (
                load([*options[:3],{**options[-1],'chapter_title':'不匹配'}]),
                selected,
            ):
                self.assertFalse(run(bad,'blocked', **({'vertical': True} if bad==selected else {})).success)
                self.assertFalse((root/'blocked').exists())
            self.assertFalse(run(selected,authored_sidenote=selected.placements[2].selection).success)
            source.write_text(manuscript.replace(payloads[2]['note'],'这条旁注已修改。'),encoding='utf-8')
            self.assertFalse(run(selected).success)
            self.assertEqual(artifact.read_bytes(),frozen)
