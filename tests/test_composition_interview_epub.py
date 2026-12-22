import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_composition import load_authored_composition
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class CompositionInterviewEpubTest(unittest.TestCase):
    def test_four_exact_exchanges_native_skeleton_and_disjoint_letter(self):
        with TemporaryDirectory() as temp:
            root=Path(temp)
            source=root/'interview.txt'
            parent=root/'composition.json'
            letter=dict(chapter_index=1,date='五月十五日',salutation='审稿人您好：',
                        paragraphs=['我把访问记录整理完了。'],signoff='小岑 敬上')
            long_answer='长答原文'+('LongUnbrokenLabel'*15)+'还会保留段落。'
            exchanges=[
                dict(question='最早的观察发生在哪里？',answer=['是在桥头。','天刚亮。','我们后来换了地点。']),
                dict(question='样本有没有编号？',answer=[long_answer]),
                dict(question='第一次记录用了多久？',answer=['我们一共记录了半个小时。']),
                dict(question='为什么要复查？',answer=['为了核对前后差异。','复查日期写在正文后。']),
            ]
            request=dict(chapter_index=0,exchanges=exchanges)
            canonical=[
                '第一章 访问', '以下是当日的访问记录。',
                *[line for exchange in exchanges for line in (exchange['question'],*exchange['answer'])],
                '访问到这里结束。','第二章 附信','这是访谈结束后收到的来信。',
                letter['date'],letter['salutation'],*letter['paragraphs'],letter['signoff'],'我们把信封存档。'
            ]
            source.write_text('\n\n'.join(canonical),encoding='utf-8')
            (root/'letter.json').write_text(json.dumps(letter,ensure_ascii=False),encoding='utf-8')
            def plan(chapter_title='第一章 访问', interview=request):
                (root/'interview.json').write_text(json.dumps(interview,ensure_ascii=False),encoding='utf-8')
                parent.write_text(json.dumps(dict(schema='autobookforge.authored-composition.v1',placements=[
                    dict(kind='letter',chapter_title='第二章 附信',selection='letter.json'),
                    dict(kind='interview',chapter_title=chapter_title,selection='interview.json'),
                ]),ensure_ascii=False),encoding='utf-8')
                return load_authored_composition(parent)

            pipe=AutoBookPipeline(cache_dir=str(root/'cache'))
            def export(selection, dest='out'):
                return pipe.run(str(source),PipelineOptions(output_dir=str(root/dest),cover=False,correct_level=0,
                    font_embed='none',use_cache=False,authored_composition=selection))
            selected=plan()
            result=export(selected)
            self.assertTrue(result.success,result.message)
            self.assertTrue(result.epub_check['ok'])
            path=Path(result.output_files['epub'])
            prior=path.read_bytes()
            with ZipFile(path) as z:
                css=z.read('EPUB/style/main.css').decode()
                self.assertIn('.abf-interview dl { margin: 1.3em 0; overflow-wrap: anywhere;',css)
                self.assertIn('.abf-interview dd { grid-column: 2; margin-block: .25em .9em; min-width: 0;',css)
                chapter=ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
                body=chapter.find(".//*[@class='chapter-body']")
                before,interview,after=list(body)
                self.assertEqual(before.text,'以下是当日的访问记录。')
                self.assertEqual(after.text,'访问到这里结束。')
                definitions=list(interview.find('{*}dl'))
                self.assertEqual([el.tag.rsplit('}',1)[-1] for el in definitions],['dt','dd']*4)
                for i,exchange in enumerate(exchanges):
                    self.assertEqual(definitions[i*2].text,exchange['question'])
                    self.assertEqual([el.text for el in definitions[i*2+1].findall('{*}p')],exchange['answer'])
                letter_chapter=ET.fromstring(z.read('EPUB/chap_0001.xhtml'))
                self.assertIsNone(letter_chapter.find(".//*[@class='abf-interview']"))
                self.assertIsNotNone(letter_chapter.find(".//*[@class='abf-letter']"))
            self.assertFalse(export(plan('第一章 旧标题'),'blocked').success)
            self.assertFalse(export(plan(interview={**request,'chapter_index':7}),'blocked').success)
            self.assertFalse((root/'blocked').exists())
            self.assertTrue(export(plan(interview={**request,'exchanges':exchanges[:2]}),'two-exchanges').success)
            with self.assertRaises(ValueError):
                plan(interview={**request,'chapter_index':1})
            for malformed in (exchanges[:1], [*exchanges,exchanges[0]],
                              [exchanges[0],{**exchanges[1],'question':exchanges[0]['question']}],
                              [{**exchanges[0],'answer':[]},exchanges[1]]):
                with self.assertRaises(ValueError):
                    plan(interview={**request,'exchanges':malformed})
            source.write_text('\n\n'.join(canonical[:8]+['插入其他原文。']+canonical[8:]),encoding='utf-8')
            self.assertFalse(export(selected).success)
            extra=[line for exchange in exchanges for line in (exchange['question'],*exchange['answer'])]
            source.write_text('\n\n'.join(canonical+extra),encoding='utf-8')
            self.assertFalse(export(selected).success)
            self.assertEqual(path.read_bytes(),prior)
