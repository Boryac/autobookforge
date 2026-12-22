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
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from test_inline_epub_figure import png


class SameChapterArtTest(unittest.TestCase):
    def test_explicit_two_roles_use_distinct_assets_and_native_css_off_order(self):
        with TemporaryDirectory() as temp:
            d=Path(temp)
            names=('第一章 门灯','第二章 渡口','第三章 后记')
            lead='我先写下当时看到的景象。'
            para='我在门灯下写完了信。'
            after='写完信后，我把它收进信封。'
            letter=dict(chapter_index=0,date='雨季六月',salutation='读者您好：',paragraphs=[para],signoff='记录人敬上')
            timeline=dict(chapter_index=1,title='在渡口观察',events=[
                dict(date_label='早晨',event='我们看见一艘渡船。'),
                dict(date_label='傍晚',event='我们沿着旧路回去。'),
            ])
            bodies=([lead,letter['date'],letter['salutation'],para,letter['signoff'],after],
                    ['下面依次记了两次观察。',timeline['title'],
                     *[v for e in timeline['events'] for v in (e['date_label'],e['event'])],'最后一天的记录以上。'],
                    ['这里不添加图片，保留普通正文。'])
            src=d/'book.txt'
            src.write_text('\n\n'.join(line for n,b in zip(names,bodies) for line in [n,*b]),encoding='utf-8')
            def save(name,payload):
                p=d/name
                p.write_text(json.dumps(payload,ensure_ascii=False),encoding='utf-8')
                return p
            picks=[]
            for i,(kind,payload) in enumerate((('letter',letter),('timeline',timeline))):
                child=save(kind+'.json',payload)
                picks.append(dict(kind=kind,selection=child.name,chapter_title=names[i]))
            layout=load_authored_composition(save('composition.json',dict(
                schema='autobookforge.authored-composition.v1',placements=picks)))
            texture,image=png((420,240)),png((480,280))
            (d/'texture.png').write_bytes(texture)
            (d/'map.png').write_bytes(image)
            wm=dict(chapter_index=0,chapter_title=names[0],png='texture.png',sha256=sha256(texture).hexdigest(),
                    credit='纸纹 <作者制> & 说明')
            op=dict(chapter_index=0,chapter_title=names[0],placement='chapter_opener',png='map.png',
                    sha256=sha256(image).hexdigest(),alt='门灯旁的手绘地图',caption='第一章手绘地图。')
            background=load_chapter_watermark(save('texture.json',wm))
            opener=load_inline_figure(save('figure.json',op))
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(path='out',texture_selection=background,figure_selection=opener,compose=layout,**opts):
                return pipe.run(str(src),PipelineOptions(output_dir=str(d/path),cover=False,correct_level=0,
                    font_embed='none',use_cache=False,authored_composition=compose,inline_figure=figure_selection,
                    chapter_watermark=texture_selection,style='openfolio',**opts))
            stacked=run(stack_chapter_art=True)
            self.assertTrue(stacked.success,stacked.message)
            self.assertTrue(stacked.epub_check['ok'])
            path=Path(stacked.output_files['epub'])
            old=path.read_bytes()
            old_background=run('background-only',figure_selection=None)
            old_figure=run('figure-only',texture_selection=None)
            self.assertTrue(old_background.success,old_background.message)
            self.assertTrue(old_figure.success,old_figure.message)
            def wrapper(archive,i=0):
                return ET.fromstring(archive.read(f'EPUB/chap_{i:04d}.xhtml')).find('.//{*}body/{*}div')
            with ZipFile(path) as complete, ZipFile(old_background.output_files['epub']) as back, \
                    ZipFile(old_figure.output_files['epub']) as fig:
                header,figure,body=wrapper(complete)
                self.assertEqual(ET.tostring(header),ET.tostring(wrapper(back)[0]))
                self.assertEqual(ET.tostring(figure),ET.tostring(wrapper(fig)[1]))
                self.assertEqual(ET.tostring(body),ET.tostring(wrapper(back)[1]))
                self.assertEqual(ET.tostring(body),ET.tostring(wrapper(fig)[2]))
                for i in (1,2):
                    self.assertEqual(complete.read(f'EPUB/chap_{i:04d}.xhtml'),back.read(f'EPUB/chap_{i:04d}.xhtml'))
                self.assertEqual(header.findtext('{*}h1'),names[0])
                self.assertEqual(header.findtext('{*}p'),wm['credit'])
                self.assertIsNone(header.find('.//{*}img'))
                self.assertEqual(figure.findtext('{*}figcaption'),op['caption'])
                img=figure.find('{*}img')
                self.assertEqual(img.get('alt'),op['alt'])
                self.assertEqual(complete.read('EPUB/'+img.get('src')),image)
                member='images/chapter-watermark-001.png'
                self.assertEqual(complete.read('EPUB/'+member),texture)
                css=complete.read('EPUB/style/main.css').decode()
                self.assertIn('position: relative;',css)
                self.assertIn('.abf-chapter-watermark::before {',css)
                self.assertIn('background-image: url("../'+member+'")',css)
                opf=ET.fromstring(complete.read('EPUB/content.opf'))
                self.assertCountEqual([i.get('href') for i in opf.findall(".//{*}item[@media-type='image/png']")],
                                      [member,img.get('src')])
                self.assertEqual([x.text for x in body if x.tag.endswith('}p')],[lead,after])
                self.assertIsNotNone(body.find(".//*[@class='abf-letter']"))

            same=load_inline_figure(save('same.json',{**op,'png':'texture.png','sha256':wm['sha256']}))
            late=load_inline_figure(save('wrong-chapter.json',{**op,'chapter_index':1,'chapter_title':names[1]}))
            stale=load_chapter_watermark(save('stale.json',{**wm,'chapter_title':'已更名的章节'}))
            inline=load_inline_figure(save('inline.json',{
                **{key:val for key,val in op.items() if key not in ('placement','chapter_title')},
                'after_paragraph':lead}))
            for invalid in ({},{'stack_chapter_art':True,'figure_selection':same},
                            {'stack_chapter_art':True,'figure_selection':late},
                            {'stack_chapter_art':True,'texture_selection':stale},
                            {'stack_chapter_art':True,'figure_selection':inline},
                            {'stack_chapter_art':True,'compose':None},
                            {'stack_chapter_art':True,'figure_selection':None},
                            {'stack_chapter_art':True,'vertical':True}):
                self.assertFalse(run(**invalid).success)
                self.assertFalse(run('held',**invalid).success)
                self.assertFalse((d/'held').exists())
                self.assertEqual(path.read_bytes(),old)
            book=BookSplit('Sample',[Chapter(i,n,'\n'.join(b)) for i,(n,b) in enumerate(zip(names,bodies))])
            with self.assertRaisesRegex(ValueError,'distinct PNG'):
                build_epub(book,str(d/'typed-held'/'new.epub'),authored_composition=layout,
                    chapter_watermark=background,inline_figure=same,stack_chapter_art=True)
            self.assertFalse((d/'typed-held').exists())
