import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_composition import load_authored_composition
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class CompositionTechnicalTest(unittest.TestCase):
    def test_exact_procedure_data_table_and_prior_self_check(self):
        with TemporaryDirectory() as temp:
            d=Path(temp)
            source=d/'technical-guide.txt'
            parent=d/'composition.json'
            titles=['第一章 操作卡','第二章 对照数据','第三章 自测','第四章 后记']
            procedure=dict(chapter_index=0,title='记录一张纸样',preparation=['准备空白卡和铅笔。'],
                steps=['给一张纸样编写号码。','将观察到的纹理写在记录卡上。'],
                verification='复核记录卡和纸样的号码一致。',caution='不要遮挡号码。')
            long_value='SampleIdentifier'*8
            table=dict(chapter_index=1,caption='留档编码对照',header=['编号','编码'],
                rows=[['纸样甲',long_value],['纸样乙','附录第二栏']])
            check=dict(chapter_index=2,question='记录卡用于什么用途？', options=['复核纸样编号','遮住纸样编号'],
                answer='复核纸样编号',explanation='记录卡与纸样上的编号必须一致。')
            rows=[
                [titles[0],'操作前请读完整张卡。',procedure['title'],*procedure['preparation'],
                 *procedure['steps'],procedure['verification'],procedure['caution'],'下次操作可以换一张纸样。'],
                [titles[1],'表格提供原样记录，不作统计推断。',table['caption'],
                 *[' | '.join(row) for row in (table['header'],*table['rows'])],'新登记的纸样请另加记录。'],
                [titles[2],'下面的问题由原稿给出。',check['question'],*check['options'],check['answer'],
                 check['explanation'],'读完可以返回操作卡核对。'],
                [titles[3],'最后保留原始记录，便于比较各个样本。'],
            ]
            files=[]
            for i,(kind,data) in enumerate(zip(('procedure','reference-table','self-check'),(procedure,table,check))):
                filename=kind+'.json'
                (d/filename).write_text(json.dumps(data,ensure_ascii=False),encoding='utf-8')
                files.append(dict(kind=kind,chapter_title=titles[i],selection=filename))
            def load(placements):
                parent.write_text(json.dumps(dict(schema='autobookforge.authored-composition.v1',placements=placements),
                                            ensure_ascii=False),encoding='utf-8')
                return load_authored_composition(parent)
            def write(data):
                source.write_text('\n\n'.join(line for chapter in data for line in chapter),encoding='utf-8')
            write(rows)
            picked=load(files[::-1])
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(design=picked, folder='out'):
                return pipe.run(str(source),PipelineOptions(output_dir=str(d/folder),cover=False,
                    style='工序',correct_level=0,font_embed='none',use_cache=False,authored_composition=design))
            result=run()
            self.assertTrue(result.success,result.message)
            self.assertTrue(result.epub_check['ok'])
            artifact=Path(result.output_files['epub'])
            frozen=artifact.read_bytes()
            with ZipFile(artifact) as z:
                css=z.read('EPUB/style/main.css')
                self.assertIn(b'grid-template-columns: minmax(6em, 1fr) minmax(0, 4fr)',css)
                self.assertIn(b'.abf-reference-table',css)
                self.assertIn(b'.abf-procedure',css)
                for i,title in enumerate(titles):
                    ch=ET.fromstring(z.read(f'EPUB/chap_{i:04d}.xhtml'))
                    self.assertEqual(ch.findtext('.//{*}h1'),title)
                    ids=[el.get('id') for el in ch.iter() if 'id' in el.attrib]
                    self.assertEqual(len(ids),len(set(ids)))
                    body=ch.find(".//*[@class='chapter-body']")
                    self.assertEqual(body[0].text,rows[i][1])
                    self.assertEqual(body[-1].text,rows[i][-1])
                    if i==0:
                        unit=body.find("./*[@class='abf-procedure']")
                        h2,prep,steps,checked,caution=list(unit)
                        self.assertEqual(h2.text,procedure['title'])
                        self.assertEqual([el.text for el in prep.findall('{*}ul/{*}li')],procedure['preparation'])
                        self.assertEqual([el.text for el in steps.findall('{*}ol/{*}li')],procedure['steps'])
                        self.assertEqual(checked.findtext('{*}p'),procedure['verification'])
                        self.assertEqual(caution.findtext('{*}p'),procedure['caution'])
                    elif i==1:
                        grid=body.find('{*}table')
                        self.assertEqual(grid.findtext('{*}caption'),table['caption'])
                        self.assertEqual([(el.get('scope'),el.text) for el in grid.findall('{*}thead/{*}tr/{*}th')],
                                         [('col',name) for name in table['header']])
                        for idx, pair in enumerate(grid.findall('{*}tbody/{*}tr')):
                            self.assertEqual(pair[0].get('scope'),'row')
                            self.assertEqual([''.join(cell.itertext()) for cell in pair],table['rows'][idx])
                        self.assertTrue(grid.findall('.//{*}td/{*}wbr'))
                    elif i==2:
                        self.assertIsNotNone(body.find(".//*[@class='abf-self-check']/{*}details"))
                    else:
                        self.assertEqual(len(body),1)
            self.assertFalse(run(load([files[0],{**files[1],'chapter_title':'过期'},files[2]]),'stale').success)
            self.assertFalse((d/'stale').exists())
            for bad_body in ([rows[0], [*rows[1][:4],'纸样甲 | 已修改',*rows[1][5:]],rows[2],rows[3]],
                             [[*rows[0][:4],rows[0][5],rows[0][4],*rows[0][6:]],*rows[1:]],
                             [*rows[:3], [*rows[3],*rows[1][2:-1]]]):
                write(bad_body)
                self.assertFalse(run().success)
                self.assertEqual(artifact.read_bytes(),frozen)
