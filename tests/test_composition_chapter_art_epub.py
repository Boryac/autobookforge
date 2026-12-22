import json
from dataclasses import replace
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_composition import load_authored_composition
from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.chapter_watermark import ChapterWatermarkCollection, load_chapter_watermark
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from test_inline_epub_figure import png


class CompositionChapterArtTest(unittest.TestCase):
    def test_five_chapters_with_disjoint_pinned_heading_textures_and_opener_images(self):
        with TemporaryDirectory() as temp:
            root=Path(temp)
            titles=['第一章 谈话','第二章 来信','第三章 潮汐','第四章 旧渡口','第五章 后记']
            chat=[dict(speaker='小兰',message='我到了东岸。',side='left'),
                  dict(speaker='小和',message='请沿岸边过来。',side='right')]
            side=dict(paragraph='河边还留着木桩。',note='旁注：这里记的是暮春的情况。')
            letter=dict(date='暮春十一日',salutation='小和您好：',
                        paragraphs=['我已经把信件交给渡口。'],signoff='小兰 敬上')
            timeline=dict(title='潮汐观察',events=[dict(date_label='晨间',event='潮水刚刚退去。'),
                      dict(date_label='午后',event='下一轮潮水到了。')])
            chapters=[
                ['渡口边的人在等天色转亮。',*[v for turn in chat for v in (turn['speaker'],turn['message'])],
                 '对话后，他们把这段记录留在原地。',side['paragraph'],side['note'],'他们没有更改原有记录。'],
                ['读信的人先把窗打开。',letter['date'],letter['salutation'],*letter['paragraphs'],
                 letter['signoff'],'最后把信和信封一起收好。'],
                ['我们按书稿顺序整理记录。',timeline['title'],
                 *[v for event in timeline['events'] for v in (event['date_label'],event['event'])],'这是当天最后两笔记录。'],
                ['原稿在这一章只保留普通叙述。'],
                ['这里没有选中的插图或底纹，仍为通常正文。'],
            ]
            source=root/'coast.txt'
            source.write_text('\n\n'.join(line for title,block in zip(titles,chapters) for line in [title,*block]),
                              encoding='utf-8')

            def json_file(name, payload):
                file=root/name
                file.write_text(json.dumps(payload,ensure_ascii=False),encoding='utf-8')
                return file

            plan=[]
            for kind,i,payload in [('chat',0,dict(turns=chat)),('sidenote',0,side),
                                   ('letter',1,letter),('timeline',2,timeline)]:
                name=kind+'.json'
                json_file(name,dict(chapter_index=i,**payload))
                plan.append(dict(kind=kind,chapter_title=titles[i],selection=name))

            composed=load_authored_composition(json_file('design.json',dict(
                schema='autobookforge.authored-composition.v2', placements=plan[::-1])))
            images=[png((420,210)),png((440,215)),png((460,220)),png((480,230))]
            for i,blob in enumerate(images):
                (root/f'art-{i}.png').write_bytes(blob)
            base=lambda i,ch: dict(chapter_index=ch,chapter_title=titles[ch],png=f'art-{i}.png',
                                    sha256=sha256(images[i]).hexdigest())
            textures=[dict(**base(0,0),credit='底纹一 <样张>'),dict(**base(1,2),credit='底纹二 & 图录')]
            openers=[dict(**base(2,1),placement='chapter_opener',alt='渡口平面图',caption='记录一号。'),
                     dict(**base(3,3),placement='chapter_opener',alt='旧渡口影像',caption='记录二号。')]
            def watermark(rows):
                return load_chapter_watermark(json_file('watermarks.json',dict(
                    schema='autobookforge.chapter-watermarks.v1',watermarks=rows)))
            def figure(rows):
                return load_inline_figure(json_file('openers.json',dict(
                    schema='autobookforge.chapter-figures.v1',figures=rows)))
            wmarks=watermark(textures[::-1])
            figures=figure(openers[::-1])
            pipe=AutoBookPipeline(cache_dir=str(root/'cache'))
            def run(backgrounds=wmarks, pictures=figures, design=composed, output='out', **opts):
                return pipe.run(str(source),PipelineOptions(output_dir=str(root/output),cover=False,
                    correct_level=0,font_embed='none',use_cache=False,authored_composition=design,
                    chapter_watermark=backgrounds,inline_figure=pictures,**opts))
            result=run()
            self.assertTrue(result.success,result.message)
            self.assertTrue(result.epub_check['ok'])
            path=Path(result.output_files['epub'])
            frozen=path.read_bytes()
            with ZipFile(path) as z:
                css=z.read('EPUB/style/main.css').decode()
                opf=ET.fromstring(z.read('EPUB/content.opf'))
                members=[item.get('href') for item in opf.findall(".//{*}item[@media-type='image/png']")]
                self.assertEqual(len(members),len(set(members)))
                self.assertEqual(len(members),4)
                self.assertEqual(len(z.namelist()),len(set(z.namelist())))
                for ch,title in enumerate(titles):
                    doc=ET.fromstring(z.read(f'EPUB/chap_{ch:04d}.xhtml'))
                    self.assertEqual(doc.findtext('.//{*}h1'),title)
                    wrapper=doc.find('.//{*}body/{*}div')
                    prose=wrapper.find("./*[@class='chapter-body']")
                    self.assertEqual(prose[0].text,chapters[ch][0])
                    self.assertEqual(prose[-1].text,chapters[ch][-1])
                    if ch in (0,2):
                        i=ch//2
                        header=wrapper.find('{*}header')
                        ordinal=f'{i+1:03d}'
                        member=f'images/chapter-watermark-{ordinal}.png'
                        self.assertEqual(header.get('class'),f'abf-chapter-watermark abf-chapter-watermark-{ordinal}')
                        self.assertEqual(header.findtext('{*}h1'),title)
                        self.assertEqual(header.findtext('{*}p'),textures[i]['credit'])
                        self.assertEqual(list(wrapper),[header,prose])
                        self.assertEqual(z.read('EPUB/'+member),images[i])
                        self.assertIn(member,members)
                        self.assertIn(f'.abf-chapter-watermark-{ordinal}::before {{ background-image: url("../{member}")',css)
                    elif ch in (1,3):
                        i=ch//2
                        illustration=wrapper.find('{*}figure')
                        img=illustration.find('{*}img')
                        self.assertEqual(list(wrapper),[wrapper.find('{*}h1'),illustration,prose])
                        self.assertEqual(img.get('alt'),openers[i]['alt'])
                        self.assertEqual(illustration.findtext('{*}figcaption'),openers[i]['caption'])
                        self.assertEqual(z.read('EPUB/'+img.get('src')),images[i+2])
                    else:
                        self.assertEqual(list(wrapper),[wrapper.find('{*}h1'),prose])
                    for marker in {0:('abf-chat','abf-sidenote'),1:('abf-letter',),
                                  2:('abf-timeline',)}.get(ch,()):
                        self.assertIsNotNone(prose.find(f"./*[@class='{marker}']"))
            combined_overlap=figure([{**openers[0],'chapter_index':0,'chapter_title':titles[0]},openers[1]])
            duplicate=ChapterWatermarkCollection((wmarks.watermarks[0],replace(wmarks.watermarks[1],
                chapter_index=wmarks.watermarks[0].chapter_index)))
            inline={k:v for k,v in openers[0].items() if k not in ('placement','chapter_title')}
            inline['after_paragraph']=chapters[1][0]
            for invalid_bg, invalid_fg in (
                (watermark([textures[0],{**textures[1],'chapter_title':'过期'}]),figures),
                (duplicate,figures),(wmarks,combined_overlap),(wmarks,figure([inline,openers[1]])),
            ):
                self.assertFalse(run(invalid_bg,invalid_fg).success)
                self.assertFalse(run(invalid_bg,invalid_fg,output='held').success)
                self.assertFalse((root/'held').exists())
                self.assertEqual(path.read_bytes(),frozen)
            self.assertFalse(run(design=None,output='old-combination').success)
            self.assertFalse(run(output='segment',page_ornament='segment').success)
            book=BookSplit('Coast',[Chapter(i,title,'\n'.join(block)) for i,(title,block) in enumerate(zip(titles,chapters))])
            with self.assertRaisesRegex(ValueError,'different chapters'):
                build_epub(book,str(root/'direct-held'/'blocked.epub'),authored_composition=composed,
                           chapter_watermark=wmarks,inline_figure=combined_overlap)
            self.assertFalse((root/'direct-held').exists())
            v1=load_authored_composition(json_file('v1.json',dict(
                schema='autobookforge.authored-composition.v1',placements=plan[1:])))
            self.assertTrue(run(output='v1',design=v1).success)
            self.assertTrue(run(output='single-watermark',backgrounds=wmarks.watermarks[0]).success)
