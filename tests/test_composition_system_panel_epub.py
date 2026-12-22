import json
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_composition import load_authored_composition
from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.chapter_watermark import load_chapter_watermark
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from test_inline_epub_figure import png


class CompositionSystemPanelTest(unittest.TestCase):
    def test_v1_and_v2_package_exact_panel_in_its_chapter_and_keep_asset_guards(self):
        with TemporaryDirectory() as temp:
            d=Path(temp)
            titles=['第一章 旧灯','第二章 夜谈','第三章 归信']
            panel=dict(chapter_index=0,chapter_title=titles[0],title='【系统】观察日志',
                       rows=['灯已经亮了。','记录：北窗 & 东门。'])
            chat=dict(chapter_index=1,turns=[
                dict(speaker='小陈',message='我到了渡口。',side='left'),
                dict(speaker='小董',message='我在灯下面等你。',side='right')])
            sidenote=dict(chapter_index=1,paragraph='他们在渡口等到天亮。',note='手稿另记：当日并未下雨。')
            letter=dict(chapter_index=2,date='春分',salutation='收信人您好：',
                paragraphs=['这是渡口寄来的信。'],signoff='夜班记录员 敬上')
            ordinary='他低声说：“【系统】不是人名。”'
            authored_content=[
                [ordinary,panel['title'],*panel['rows'],'最后他把记录册放到了桌上。'],
                ['他们先作了个简短约定。',*[value for turn in chat['turns'] for value in (turn['speaker'],turn['message'])],
                 sidenote['paragraph'],sidenote['note'],'两个人回到屋里后，灯仍亮着。'],
                ['这里收录当天寄来的原信。',letter['date'],letter['salutation'],*letter['paragraphs'],letter['signoff'],
                 '记录者补上了归档日期。'],
            ]
            text='\n\n'.join(line for chapter,rows in zip(titles,authored_content) for line in (chapter,*rows))
            manuscript=d/'book.txt'
            manuscript.write_text(text,encoding='utf-8')
            def save(name,data):
                path=d/name
                path.write_text(json.dumps(data,ensure_ascii=False),encoding='utf-8')
                return path
            options=[]
            for kind, payload in (('system-panel',panel),('chat',chat),('sidenote',sidenote),('letter',letter)):
                spec=save(kind+'.json',payload)
                options.append(dict(kind=kind,selection=spec.name,chapter_title=titles[payload['chapter_index']]))
            def load(version, placements):
                return load_authored_composition(save('composition.json',dict(
                    schema=f'autobookforge.authored-composition.v{version}',placements=placements)))
            primary=load(1,[options[i] for i in (3,1,0)])
            same_chapter_pair=load(2,options[::-1])

            art=png((430,220))
            (d/'opener.png').write_bytes(art)
            opener=load_inline_figure(save('opener.json',dict(chapter_index=0,chapter_title=titles[0],
                png='opener.png',sha256=sha256(art).hexdigest(),alt='旧灯的手绘图',caption='第一章图注。',
                placement='chapter_opener')))
            texture=png((410,220))
            (d/'texture.png').write_bytes(texture)
            overlapping=load_chapter_watermark(save('texture.json',dict(chapter_index=0,chapter_title=titles[0],
                png='texture.png',sha256=sha256(texture).hexdigest(),credit='第零章底纹署名')))
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(plan, output='out', **kwargs):
                return pipe.run(str(manuscript),PipelineOptions(output_dir=str(d/output),cover=False,
                    correct_level=0,font_embed='none',use_cache=False,inline_figure=opener,authored_composition=plan,**kwargs))
            for design in (primary,same_chapter_pair):
                output='out-'+design.schema[-2:]
                result=run(design,output)
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
                path=Path(result.output_files['epub'])
                with ZipFile(path) as z:
                    css=z.read('EPUB/style/main.css')
                    self.assertEqual(css.count(b'.abf-system-panel {'),2)  # root and media rules, not duplicated
                    for i,title in enumerate(titles):
                        doc=ET.fromstring(z.read(f'EPUB/chap_{i:04d}.xhtml'))
                        self.assertEqual(doc.findtext('.//{*}h1'),title)
                        wrapper=doc.find('.//{*}body/{*}div')
                        content=wrapper.find(".//*[@class='chapter-body']")
                        actual=content.find(".//*[@class='abf-system-panel']")
                        if i==0:
                            before,panel_node,after=list(content)
                            self.assertEqual((before.text,after.text),(ordinary,authored_content[0][-1]))
                            self.assertEqual(panel_node.findtext('{*}h2'),panel['title'])
                            self.assertEqual([p.text for p in panel_node.findall('{*}div/{*}p')],panel['rows'])
                            img=wrapper.find('{*}figure/{*}img')
                            self.assertEqual(z.read('EPUB/'+img.get('src')),art)
                        else:
                            self.assertIsNone(actual)
                            self.assertIsNotNone(content.find(f".//*[@class='{('abf-chat','abf-letter')[i-1]}']"))
                            if i==1:
                                self.assertEqual(content.find(".//*[@class='abf-sidenote']") is not None,design==same_chapter_pair)
                original=path.read_bytes()
                self.assertFalse(run(design,output,chapter_watermark=overlapping).success)
                self.assertEqual(path.read_bytes(),original)
            # Neither schema grants permission to pair the panel with another block.
            wrong=save('conflict.json',{**panel,'chapter_index':1,'chapter_title':titles[1]})
            for v in (1,2):
                with self.assertRaises(ValueError):
                    load(v,[options[1],dict(kind='system-panel',selection=wrong.name,chapter_title=titles[1])])
            stale=save('stale.json',{**panel,'chapter_title':'第一章 过期'})
            wrong_title=load(1,[{**options[0],'selection':stale.name},options[-1]])
            self.assertFalse(run(wrong_title,'blocked').success)
            self.assertFalse((d/'blocked').exists())
            original=path.read_bytes()
            manuscript.write_text(text+'\n\n'+'\n'.join([panel['title'],*panel['rows']]),encoding='utf-8')
            self.assertFalse(run(same_chapter_pair,'out-v2').success)
            self.assertEqual(path.read_bytes(),original)
