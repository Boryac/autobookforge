from dataclasses import replace
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core import authored_composition as composition
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


def write_fixture(root):
    titles=['一','二','三','四','五','六','七','八','九','十','十一','十二']
    placements, chapters, expectations = [], [], []
    manifest = root/'design.json'
    for i, number in enumerate(titles):
        chapter=f'第{number}章 试读{number}'
        kind = ('letter','chat','timeline','sidenote','self-check')[i % 5]
        token=f'样章{number}'
        if kind == 'letter':
            payload=dict(date=token+'日期',salutation=token+'收信人：',paragraphs=[token+'写了一封信。'],signoff=token+'落款')
            rows=[payload['date'],payload['salutation'],*payload['paragraphs'],payload['signoff']]
        elif kind == 'chat':
            payload=dict(turns=[dict(speaker=token+'甲',message=token+'我到了。',side='left'),
                                dict(speaker=token+'乙',message=token+'请坐。',side='right')])
            rows=[x for t in payload['turns'] for x in (t['speaker'],t['message'])]
        elif kind == 'timeline':
            payload=dict(title=token+'纪事',events=[dict(date_label='初春',event=token+'启程。'),
                                                    dict(date_label='暮春',event=token+'返回。')])
            rows=[payload['title'],*[x for e in payload['events'] for x in (e['date_label'],e['event'])]]
        elif kind == 'sidenote':
            payload=dict(paragraph=token+'这里有一条正文。',note=token+'这是一则旁注。')
            rows=[payload['paragraph'],payload['note']]
        elif kind == 'self-check':
            payload=dict(question=token+'这里写了谁？', options=[token+'小林', token+'小雨'],
                         answer=token+'小林', explanation=token+'文中已提到她。')
            rows=[payload['question'],*payload['options'],payload['answer'],payload['explanation']]
        payload['chapter_index']=i
        name=f'select-{i}.json'
        (root/name).write_text(json.dumps(payload,ensure_ascii=False),encoding='utf-8')
        placements.append(dict(kind=kind,selection=name,chapter_title=chapter))
        chapters.extend([chapter,token+'正文在选段前。',*rows,token+'正文在选段后。'])
        expectations.append((chapter,kind,rows))
    body='\n\n'.join(chapters)
    def write(rows):
        manifest.write_text(json.dumps(dict(schema='autobookforge.authored-composition.v1',placements=rows),
                                       ensure_ascii=False),encoding='utf-8')
        return composition.load_authored_composition(manifest)
    return body, expectations, placements, write


class CompositionScaleEpubTest(unittest.TestCase):
    def test_twelve_chapter_proof_and_strict_count_budget_uniqueness(self):
        with TemporaryDirectory() as tmp:
            root=Path(tmp)
            manuscript, expected, rows, write=write_fixture(root)
            final=root/'book.txt'
            final.write_text(manuscript,encoding='utf-8')
            plan=write(list(reversed(rows)))
            self.assertEqual([x.selection.chapter_index for x in plan.placements],list(range(12)))
            # Raw validation must not rewrap the whole source in a synthetic BookSplit.
            with patch.object(composition,'BookSplit',side_effect=AssertionError('no synthetic whole-book parse')):
                composition.validate_composition_source(manuscript.replace('\n','\r\n'),plan)
                composition.validate_composition_source(manuscript.replace('\n','\r'),plan)
                with self.assertRaises(ValueError):
                    composition.validate_composition_source(manuscript+'\n\n'+'\n'.join(expected[8][2]),plan)
            pipeline=AutoBookPipeline(cache_dir=str(root/'cache'))
            def run(selection, destination='out'):
                return pipeline.run(str(final),PipelineOptions(output_dir=str(root/destination),cover=False,
                    correct_level=0,font_embed='none',use_cache=False,authored_composition=selection))
            good=run(plan)
            self.assertTrue(good.success,good.message)
            self.assertTrue(good.epub_check['ok'])
            epub=Path(good.output_files['epub'])
            original=epub.read_bytes()
            with ZipFile(epub) as z:
                for i,(title,kind,authored) in enumerate(expected):
                    ch=ET.fromstring(z.read(f'EPUB/chap_{i:04d}.xhtml'))
                    self.assertEqual(ch.find('.//{*}h1').text,title)
                    block=ch.find(f".//*[@class='abf-{kind}']")
                    self.assertIsNotNone(block)
                    whole=''.join(block.itertext())
                    cursor=0
                    for line in authored:
                        begin=whole.find(line,cursor)
                        self.assertGreaterEqual(begin,cursor)
                        cursor=begin+len(line)
                    ids=[el.get('id') for el in ch.iter() if 'id' in el.attrib]
                    self.assertEqual(len(ids),len(set(ids)))
            self.assertFalse(run(write([*rows[:-1],{**rows[-1],'chapter_title':'第十二章 过期'}]),'no-title').success)
            self.assertFalse((root/'no-title').exists())
            with self.assertRaises(ValueError):
                write([*rows,rows[0]])
            duplicate=replace(plan.placements[-1].selection,chapter_index=0)
            self.assertFalse(run(replace(plan,placements=(*plan.placements[:-1],
                replace(plan.placements[-1],selection=duplicate)))).success)
            final.write_text(manuscript.replace(expected[-1][2][-1],'原文已修改。'),encoding='utf-8')
            self.assertFalse(run(plan).success)
            self.assertEqual(epub.read_bytes(),original)
            # Exactly 192 KiB is accepted; one extra child byte is held, even
            # though each selected child remains below its own type-specific cap.
            sizes=[16*1024]*12
            for i in (0,5,10): sizes[i]+=512
            for i in (1,6,11): sizes[i]-=512
            for i,size in enumerate(sizes):
                path=root/f'select-{i}.json'
                raw=path.read_bytes()
                path.write_bytes(raw+b' '*(size-len(raw)))
            self.assertEqual(len(write(rows).placements),12)
            path=root/'select-11.json'
            path.write_bytes(path.read_bytes()+b' ')
            with self.assertRaisesRegex(ValueError,'budget'):
                write(rows)
