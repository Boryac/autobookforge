import json
from dataclasses import replace
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_composition import load_authored_composition
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class CompositionV2TechnicalInterviewTests(unittest.TestCase):
    def test_manual_and_interview_pairs_are_native_and_disjoint(self):
        with TemporaryDirectory() as temp:
            d=Path(temp)
            titles=['第一章 留档工序','第二章 采访问答','第三章 后记']
            task=dict(title='记录一张纸样',preparation=['准备铅笔和空白纸卡。'],
                      steps=['给纸样写一个编号。','把编号抄到纸卡上。'],verification='核对两处编号是否一致。')
            table=dict(caption='留档对应表',header=['样本名','存放处'],rows=[['样张甲','文件夹一'],['样张乙','文件夹二']])
            interview=dict(exchanges=[dict(question='为什么要留档？',answer=['方便再次查阅。']),
                dict(question='复核由谁完成？',answer=['当天先由我核对一遍。','次日会另请同事检查。'])])
            side=dict(paragraph='访问记录存入当天的档案袋。',note='旁注：档案袋按日期排列。')
            chapters=[
                ['先读完这一章，再开始记录。',task['title'],*task['preparation'],*task['steps'],task['verification'],
                 table['caption'],*[' | '.join(row) for row in (table['header'],*table['rows'])],
                 '纸张纹理需另外记在备注栏。'],
                ['以下是一次留档访谈的逐字记录。',
                 *[row for exchange in interview['exchanges'] for row in (exchange['question'],*exchange['answer'])],
                 side['paragraph'],side['note'],'访谈结束后，双方核对了记录。'],
                ['本章只保留普通正文，不添加任何结构。'],
            ]
            body='\n\n'.join(line for title,chapter in zip(titles,chapters) for line in [title,*chapter])
            manuscript=d/'sample.txt'
            manuscript.write_text(body,encoding='utf-8')
            def child(kind, index, fields, new_name=None):
                p=d/((new_name or kind)+'.json')
                p.write_text(json.dumps(dict(chapter_index=index,**fields),ensure_ascii=False),encoding='utf-8')
                return dict(kind=kind,chapter_title=titles[index],selection=p.name)
            selections=[
                child('reference-table',0,table),child('procedure',0,task),
                child('sidenote',1,side),child('interview',1,interview),
            ]
            def load(rows, version=2):
                manifest=d/'composition.json'
                manifest.write_text(json.dumps(dict(schema=f'autobookforge.authored-composition.v{version}',placements=rows),
                                               ensure_ascii=False),encoding='utf-8')
                return load_authored_composition(manifest)

            chosen=load(selections)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(plan, out='out'):
                return pipe.run(str(manuscript),PipelineOptions(output_dir=str(d/out),cover=False,correct_level=0,
                    font_embed='none',use_cache=False,authored_composition=plan))
            result=run(chosen)
            self.assertTrue(result.success,result.message)
            self.assertTrue(result.epub_check['ok'])
            artifact=Path(result.output_files['epub'])
            frozen=artifact.read_bytes()
            with ZipFile(artifact) as z:
                nodes=[]
                for i,title in enumerate(titles):
                    doc=ET.fromstring(z.read(f'EPUB/chap_{i:04d}.xhtml'))
                    self.assertEqual(doc.findtext('.//{*}h1'),title)
                    ids=[node.get('id') for node in doc.iter() if 'id' in node.attrib]
                    self.assertEqual(len(ids),len(set(ids)))
                    nodes.append(doc.find(".//*[@class='chapter-body']"))
                before,task_node,table_node,after=nodes[0]
                self.assertEqual((before.text,after.text),(chapters[0][0],chapters[0][-1]))
                self.assertEqual(task_node.findtext('{*}h2'),task['title'])
                self.assertEqual([li.text for li in task_node.findall('.//{*}ol/{*}li')],task['steps'])
                self.assertEqual(table_node.findtext('{*}caption'),table['caption'])
                self.assertEqual([th.get('scope') for th in table_node.findall('{*}thead//{*}th')],['col','col'])
                self.assertEqual([th.get('scope') for th in table_node.findall('{*}tbody//{*}th')],['row','row'])
                self.assertEqual([[cell.text for cell in tr] for tr in table_node.findall('{*}tbody/{*}tr')],table['rows'])
                before,q_node,note_node,after=nodes[1]
                self.assertEqual((before.text,after.text),(chapters[1][0],chapters[1][-1]))
                pairs=list(q_node.find('{*}dl'))
                self.assertEqual([el.tag.rsplit('}',1)[-1] for el in pairs],['dt','dd','dt','dd'])
                self.assertEqual([pairs[0].text,pairs[2].text],[row['question'] for row in interview['exchanges']])
                self.assertEqual([[p.text for p in el.findall('{*}p')] for el in pairs[1::2]],
                                 [row['answer'] for row in interview['exchanges']])
                p,aside=list(note_node)
                self.assertEqual(p.text,side['paragraph']+' ')
                self.assertIn(side['note'],''.join(aside.itertext()))
                self.assertEqual(p.find('.//{*}a').get('href'),'#'+aside.get('id'))
                self.assertEqual(aside.find('.//{*}a').get('href'),'#'+p.find('.//{*}a').get('id'))
                self.assertEqual([el.text for el in nodes[2]],chapters[2])
            # The decoded plan is also an explicit typed builder input.
            book=BookSplit('Sample',[Chapter(i,title,'\n'.join(block))
                                     for i,(title,block) in enumerate(zip(titles,chapters))])
            via_builder=d/'typed.epub'
            build_epub(book,str(via_builder),authored_composition=chosen)
            with ZipFile(via_builder) as typed, ZipFile(artifact) as via_pipeline:
                self.assertEqual(typed.read('EPUB/chap_0000.xhtml'),via_pipeline.read('EPUB/chap_0000.xhtml'))
                self.assertEqual(typed.read('EPUB/chap_0001.xhtml'),via_pipeline.read('EPUB/chap_0001.xhtml'))

            bad_proc=child('procedure',0,{**task,'caution':table['caption']},'overlap-procedure')
            bad_side=child('sidenote',1,{'paragraph':interview['exchanges'][-1]['answer'][-1],
                          'note':side['paragraph']},'overlap-sidenote')
            for conflict in (load([selections[0],bad_proc,*selections[2:]]),
                             load([*selections[:2],bad_side,selections[-1]])):
                self.assertFalse(run(conflict).success)
                self.assertFalse(run(conflict,'held').success)
                self.assertFalse((d/'held').exists())
                with self.assertRaisesRegex(ValueError,'same manuscript row'):
                    build_epub(book,str(d/'builder-held'/'out.epub'),authored_composition=conflict)
                self.assertFalse((d/'builder-held').exists())
                self.assertEqual(artifact.read_bytes(),frozen)
            with self.assertRaises(ValueError):
                load(selections,1)
            unsupported=child('sidenote',0,side,'unsupported')
            with self.assertRaises(ValueError):
                load([selections[0],unsupported])
            # Schema stays part of the typed API, not just a manifest parser switch.
            with self.assertRaises(ValueError):
                build_epub(book,str(d/'builder-held'/'out.epub'),
                           authored_composition=replace(chosen,schema='autobookforge.authored-composition.v1'))
