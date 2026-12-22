from dataclasses import replace
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import json
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.chapter_watermark import load_chapter_watermark
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from test_inline_epub_figure import png


class ChapterWatermarkCollectionEpubTest(unittest.TestCase):
    def test_sorted_pinned_styles_and_title_credit_scope_in_actual_archive(self):
        guide=Path('docs/CHAPTER-OPENER-FIGURE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        text=guide.split(fence+'text\n',1)[1].split('\n'+fence,1)[0]
        text+='\n\n第三章 回望\n\n傍晚我骑车回家，写下了白天的所见，准备明早再来观察。'
        titles=['第一章 潮线','第二章 归岸']
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            src=d/'book.txt'
            src.write_text(text,encoding='utf-8')
            figures=[png((900,420)),png((600,400))]
            rows=[]
            for i,blob in enumerate(figures):
                name=f'private-picture-{i}.png'
                (d/name).write_bytes(blob)
                rows.append(dict(chapter_index=i,chapter_title=titles[i],png=name,sha256=sha256(blob).hexdigest(),
                                 credit=f'图案 {i+1} <留白> & 说明'))
            manifest=d/'watermarks.json'
            def select(parts):
                manifest.write_text(json.dumps({'schema':'autobookforge.chapter-watermarks.v1','watermarks':parts}),
                                    encoding='utf-8')
                return load_chapter_watermark(manifest)
            selected=select(list(reversed(rows)))
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(selection,**opts):
                return pipe.run(str(src),PipelineOptions(output_dir=str(d/'out'),cover=False,llm=False,
                     correct_level=0,font_embed='none',use_cache=False,chapter_watermark=selection,**opts))

            result=run(selected)
            self.assertTrue(result.success,result.message)
            self.assertTrue(result.epub_check['ok'])
            artifact=Path(result.output_files['epub'])
            exact=artifact.read_bytes()
            def assert_packaged():
                with ZipFile(artifact) as z:
                    css=z.read('EPUB/style/main.css').decode()
                    opf=ET.fromstring(z.read('EPUB/content.opf'))
                    png_members=[a for a in opf.findall(".//{*}item[@media-type='image/png']")]
                    self.assertEqual(len(png_members),2)
                    self.assertEqual(css.count('background-image:'),2)
                    for i, blob in enumerate(figures):
                        ordinal=f'{i+1:03d}'
                        archive_path=f'images/chapter-watermark-{ordinal}.png'
                        self.assertEqual(z.read('EPUB/'+archive_path),blob)
                        self.assertEqual(png_members[i].get('id'),'chapter_watermark_'+ordinal)
                        self.assertEqual(png_members[i].get('href'),archive_path)
                        self.assertIn(f'.abf-chapter-watermark.abf-chapter-watermark-{ordinal}::before {{ background-image: url("../{archive_path}")',css)
                        self.assertNotIn(rows[i]['png'],css)
                        root=ET.fromstring(z.read(f'EPUB/chap_{i:04d}.xhtml'))
                        header=root.find('.//{*}header')
                        self.assertEqual(header.get('class'),f'abf-chapter-watermark abf-chapter-watermark-{ordinal}')
                        self.assertEqual(header.find('{*}h1').text,titles[i])
                        self.assertEqual(header.find('{*}p').text,rows[i]['credit'])
                    plain=ET.fromstring(z.read('EPUB/chap_0002.xhtml'))
                    self.assertIsNone(plain.find('.//{*}header'))
                    self.assertEqual(plain.find('.//{*}h1').text,'第三章 回望')
            assert_packaged()
            for bad,opts in ((select([rows[0],{**rows[1],'chapter_title':'Stale'}]),{}),
                             (selected,{'vertical':True}),(selected,{'page_ornament':'segment'})):
                self.assertFalse(run(bad,**opts).success)
                self.assertEqual(artifact.read_bytes(),exact)
            self.assertTrue(run(select(rows)).success)
            assert_packaged()
            duplicate=BookSplit('Duplicate',[Chapter(0,titles[0],'a.'),Chapter(1,titles[1],'b.'),Chapter(2,titles[1],'c.')])
            previous=artifact.read_bytes()
            with self.assertRaises(ValueError):
                build_epub(duplicate,str(artifact),chapter_watermark=selected)
            self.assertEqual(artifact.read_bytes(),previous)
            unique=BookSplit('Unique',[Chapter(0,titles[0],'a.'),Chapter(1,titles[1],'b.')])
            withheld=d/'missing'/'blocked.epub'
            with self.assertRaisesRegex(ValueError,'conflicts'):
                build_epub(unique,str(withheld),chapter_watermark=selected,
                           font_plan=SimpleNamespace(files=[('IMAGES/chapter-watermark-002.png',b'font')],licenses=[]))
            self.assertFalse(withheld.parent.exists())
