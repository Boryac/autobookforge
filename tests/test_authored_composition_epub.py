from dataclasses import replace
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_composition import load_authored_composition
from autobookforge.core.chapter_figure import InlineFigureCollection, load_inline_figure
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.reviewed_cover import ReviewedCover
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from test_inline_epub_figure import png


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
            def pick_figures(*records):
                f=d/'openers.json'
                data=records[0] if len(records)==1 else dict(
                    schema='autobookforge.chapter-figures.v1',figures=records)
                f.write_text(json.dumps(data,ensure_ascii=False),encoding='utf-8')
                return load_inline_figure(f)
            images=[png((440,200)),png((510,280))]
            opening=[]
            for i,data in enumerate(images):
                path=d/f'map-{i}.png'
                path.write_bytes(data)
                opening.append(dict(chapter_index=i,chapter_title=expected[i][0],placement='chapter_opener',
                                    png=path.name,sha256=sha256(data).hexdigest(),alt=f'地图 {i+1}',
                                    caption=f'第 {i+1} 张章首图。'))
            approved=png((400,600))
            reviewed=ReviewedCover(approved,sha256(approved).hexdigest())
            def run(composition, destination='out', **opts):
                return pipe.run(str(source),PipelineOptions(output_dir=str(d/destination),cover=opts.get('reviewed_cover') is not None,
                    correct_level=0,font_embed='none',use_cache=False,authored_composition=composition,**opts))
            selected=load(list(reversed(records)))
            with patch.object(pipe,'_setup_runner',side_effect=AssertionError('Composition must stay offline')):
                plain_result=run(selected,'plain-composition')
                self.assertTrue(plain_result.success,plain_result.message)
                result=run(selected,inline_figure=pick_figures(*reversed(opening)),
                           reviewed_cover=reviewed,style='marginal')
                self.assertTrue(result.success,result.message)
                self.assertFalse(run(selected,llm=True).success)
            self.assertTrue(result.epub_check['ok'])
            artifact=Path(result.output_files['epub'])
            frozen=artifact.read_bytes()
            with ZipFile(artifact) as z:
                self.assertEqual(z.read('EPUB/cover.png'),approved)
                self.assertEqual(len(z.namelist()),len(set(z.namelist())))
                opf=ET.fromstring(z.read('EPUB/content.opf'))
                png_refs=[i.get('href') for i in opf.findall('.//{*}manifest/{*}item') if i.get('media-type')=='image/png']
                self.assertEqual(set(png_refs),{'cover.png','images/figure-001.png','images/figure-002.png'})
                for i,(title,marker,rows) in enumerate(expected):
                    chapter=ET.fromstring(z.read(f'EPUB/chap_{i:04d}.xhtml'))
                    self.assertEqual(chapter.find('.//{*}h1').text,title)
                    body=chapter.find(".//{*}div[@class='chapter-body']")
                    block=body.find(f"./*[@class='{marker}']")
                    if i<2:
                        wrapper=chapter.find('.//{*}body/{*}div')
                        self.assertEqual(list(wrapper),[wrapper.find('{*}h1'),wrapper.find('{*}figure'),body])
                        figure=wrapper[1]
                        image=figure.find('{*}img')
                        self.assertEqual(image.get('alt'),opening[i]['alt'])
                        self.assertEqual(figure.find('{*}figcaption').text,opening[i]['caption'])
                        self.assertEqual(z.read('EPUB/'+image.get('src')),images[i])
                        self.assertTrue(any(child.tag.endswith('}p') for child in body))
                    else:
                        self.assertIsNone(chapter.find('.//{*}figure'))
                    tags={'h2','p','strong','span'}
                    self.assertEqual([node.text for node in block.iter() if node.tag.rsplit('}',1)[-1] in tags
                                     and node.text and node.text.strip()],rows)
                plain=z.read('EPUB/chap_0003.xhtml')
                css=z.read('EPUB/style/main.css')
                self.assertNotIn(b'<figure',plain)
                self.assertIn('这里是普通正文'.encode(),plain)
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
            plain_chapter_opener={**opening[0],'chapter_index':3,'chapter_title':'第四章 归途'}
            via_single=run(selected,'one-opener',inline_figure=pick_figures(plain_chapter_opener))
            self.assertTrue(via_single.success,via_single.message)
            with ZipFile(via_single.output_files['epub']) as z:
                plain_chapter=ET.fromstring(z.read('EPUB/chap_0003.xhtml'))
                self.assertIsNotNone(plain_chapter.find('.//{*}figure'))
                self.assertIn('这里是普通正文',''.join(plain_chapter.itertext()))
                self.assertIsNone(plain_chapter.find(".//*[@class='abf-letter']"))
            stale={**opening[1],'chapter_title':'过期章名'}
            inline={k:v for k,v in opening[1].items() if k not in {'placement','chapter_title'}}
            inline['after_paragraph']='原本的正文。'
            duplicate={**opening[1],'chapter_index':opening[0]['chapter_index']}
            with self.assertRaises(ValueError):
                pick_figures(opening[0],duplicate)
            left,right=pick_figures(*opening).figures
            illegal=InlineFigureCollection((left,replace(right,chapter_index=left.chapter_index)))
            for composition, pics in ((selected,pick_figures(opening[0],stale)),
                                      (selected,pick_figures(opening[0],inline)),
                                      (selected,pick_figures(inline)),
                                      (selected,illegal)):
                self.assertFalse(run(composition,inline_figure=pics).success)
                self.assertFalse(run(composition,'absent',inline_figure=pics).success)
                self.assertFalse((d/'absent').exists())
                self.assertEqual(artifact.read_bytes(),frozen)
            book=BookSplit('Fixture',[Chapter(0,expected[0][0],manuscript[0])])
            with self.assertRaisesRegex(ValueError,'chapter openers'):
                build_epub(book,str(d/'blocked'/'no.epub'),authored_composition=selected,
                           inline_figure=pick_figures(inline))
            self.assertFalse((d/'blocked').exists())
            source.write_text(source_text.replace(expected[1][2][1],'旧清单没有这句。'),encoding='utf-8')
            self.assertFalse(run(selected).success)
            self.assertEqual(artifact.read_bytes(),frozen)
