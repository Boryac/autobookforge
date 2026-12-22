import json
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_composition import load_authored_composition, prepare_authored_composition
from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from test_inline_epub_figure import png


class AuthoredCompositionV2EpubTest(unittest.TestCase):
    def test_disjoint_same_chapter_pairs_in_source_order_and_unsafe_compositions_hold(self):
        with TemporaryDirectory() as tmp:
            d=Path(tmp)
            source=d/'book.txt'
            raw_plan=d/'composition.json'
            titles=['第一章 晨光','第二章 渡口','第三章 归途']
            quote,attr='醒来时远处已亮。','——《晨读笔记》'
            stanzas=[['远处林梢浮云起。','案前纸上晨光落。'],['小屋静候风声过。']]
            chat=[dict(speaker='小陈',message='船在右侧。',side='left'),
                  dict(speaker='小余',message='我看到船头了。',side='right')]
            anchor,note='潮水留下三道淡淡的痕迹。','旁注：潮位观察记录已另存。'
            first=[quote,attr,'这段正文引出接下来的短诗。',*stanzas[0],*stanzas[1],'读完短诗我们继续上路。']
            second=['岸边的人停下来谈了几句。',*[value for t in chat for value in (t['speaker'],t['message'])],
                    '对话结束后，他们才去观察堤岸。',anchor,note,'他们在堤岸上留下了一张记录卡。']
            third=['这里没有选段，依然使用普通正文。']
            manuscript='\n\n'.join(line for title,body in zip(titles,(first,second,third)) for line in [title,*body])
            source.write_text(manuscript,encoding='utf-8')
            options=[
                ('verse',0,dict(stanzas=stanzas)),
                ('epigraph',0,dict(quote=quote,attribution=attr)),
                ('sidenote',1,dict(paragraph=anchor,note=note)),
                ('chat',1,dict(turns=chat)),
            ]

            def child(kind,index,record,name=None):
                name=name or kind
                p=d/(name+'.json')
                p.write_text(json.dumps(dict(chapter_index=index,**record),ensure_ascii=False),encoding='utf-8')
                return dict(kind=kind,selection=p.name,chapter_title=titles[index])

            selections=[child(*item) for item in options]

            def load(placements=selections,version=2):
                payload=dict(schema=f'autobookforge.authored-composition.v{version}',placements=placements)
                raw_plan.write_text(json.dumps(payload,ensure_ascii=False),encoding='utf-8')
                return load_authored_composition(raw_plan)

            chosen=load()
            image=png((440,200))
            (d/'map.png').write_bytes(image)
            opener=d/'opener.json'
            opener.write_text(json.dumps(dict(chapter_index=1,placement='chapter_opener',chapter_title=titles[1],
                png='map.png',sha256=sha256(image).hexdigest(),alt='渡口平面示意图',caption='渡口记录一号。'),
                ensure_ascii=False),encoding='utf-8')
            figures=load_inline_figure(opener)
            pipeline=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(plan=chosen, output='out'):
                return pipeline.run(str(source),PipelineOptions(output_dir=str(d/output),cover=False,correct_level=0,
                    font_embed='none',use_cache=False,authored_composition=plan,inline_figure=figures))
            result=run()
            self.assertTrue(result.success,result.message)
            self.assertTrue(result.epub_check['ok'])
            path=Path(result.output_files['epub'])
            frozen=path.read_bytes()

            with ZipFile(path) as z:
                def parse(i):
                    doc=ET.fromstring(z.read(f'EPUB/chap_{i:04d}.xhtml'))
                    ids=[node.get('id') for node in doc.iter() if 'id' in node.attrib]
                    self.assertEqual(len(ids),len(set(ids)))
                    return doc
                one,two,three=(parse(i) for i in range(3))
                def body(doc):
                    return doc.find(".//*[@class='chapter-body']")
                before,prose,verse,after=list(body(one))
                self.assertEqual(before.get('class'),'chapter-epigraph')
                self.assertEqual(before.findtext('{*}blockquote/{*}p'),quote)
                self.assertEqual(before.findtext('{*}figcaption'),attr)
                self.assertEqual(prose.text,first[2])
                for stanza,lines in zip(verse,stanzas):
                    self.assertEqual([el.text for el in stanza.findall('{*}span')],lines)
                self.assertEqual(after.text,first[-1])
                opener_node=two.find('.//{*}body/{*}div/{*}figure')
                self.assertEqual(opener_node.findtext('{*}figcaption'),'渡口记录一号。')
                img=opener_node.find('{*}img')
                self.assertEqual(img.get('alt'),'渡口平面示意图')
                self.assertEqual(z.read('EPUB/'+img.get('src')),image)
                intro,chat_node,middle,sidenote,end=body(two)
                self.assertEqual(intro.text,second[0])
                self.assertEqual([x.find(".//{*}p[@class='abf-chat-message']").text for x in chat_node],
                                 [item['message'] for item in chat])
                self.assertEqual(middle.text,second[5])
                self.assertEqual(sidenote.find('.//{*}p').text,anchor+' ')
                self.assertIn(note,''.join(sidenote.itertext()))
                self.assertEqual(end.text,second[-1])
                self.assertEqual([p.text for p in body(three)],third)

            def assert_hold(plan):
                self.assertFalse(run(plan).success)
                self.assertFalse(run(plan,'held').success)
                self.assertFalse((d/'held').exists())
                self.assertEqual(path.read_bytes(),frozen)
            overlap=child('verse',0,dict(stanzas=[[attr,first[2]]]),'overlap')
            overlap_plan=load([overlap,*selections[1:]])
            assert_hold(overlap_plan)
            reused_chat=child('sidenote',1,dict(paragraph=chat[-1]['message'],note=second[5]),'chat-overlap')
            assert_hold(load([*selections[:2],reused_chat,selections[3]]))
            split=BookSplit('Synthetic',[Chapter(i,title,'\n'.join(body))
                         for i,(title,body) in enumerate(zip(titles,(first,second,third)))])
            with self.assertRaisesRegex(ValueError,'same manuscript row'):
                prepare_authored_composition(split,overlap_plan)
            assert_hold(load([{**selections[0],'chapter_title':'第一章 过期'},
                              {**selections[1],'chapter_title':'第一章 过期'},*selections[2:]]))
            with self.assertRaises(ValueError):
                load(version=1)
            with self.assertRaises(ValueError):
                load([selections[0],{**selections[1],'chapter_title':'第一章 不一致'},*selections[2:]])
            with self.assertRaises(ValueError):
                load([*selections,child('verse',0,dict(stanzas=stanzas),'third-structure')])
            with self.assertRaises(ValueError):
                load([selections[0],child('verse',0,dict(stanzas=stanzas),'same-kind'),selections[3]])
            with self.assertRaises(ValueError):
                load([selections[0],child('sidenote',0,dict(paragraph=anchor,note=note),'unsupported'),selections[3]])
            v1=run(load([selections[0],selections[3]],version=1),'compatible-v1')
            self.assertTrue(v1.success,v1.message)
            source.write_text(manuscript.replace(note,'旁注内容发生变化。'),encoding='utf-8')
            assert_hold(chosen)
