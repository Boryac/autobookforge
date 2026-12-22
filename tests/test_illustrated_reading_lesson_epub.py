from dataclasses import replace
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import build_epub
from autobookforge.core.illustrated_lesson import load_illustrated_lesson
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from test_inline_epub_figure import png


class IllustratedReadingLessonEpubTest(unittest.TestCase):
    def test_real_guide_epub_binds_image_and_preserves_the_two_authored_zones(self):
        g=Path('docs/ILLUSTRATED-READING-LESSON.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(k):
            return g.split(fence+k+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            src=d/'reading.txt'
            src.write_text(sample('text'),encoding='utf-8')
            blob=png((900,420))
            data=json.loads(sample('json').replace('PNG_SHA256',sha256(blob).hexdigest()))
            (d/data['png']).write_bytes(blob)
            manifest=d/'lesson.json'
            manifest.write_text(json.dumps(data),encoding='utf-8')
            lesson=load_illustrated_lesson(manifest)
            pipeline=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(selection=lesson,**opts):
                return pipeline.run(str(src),PipelineOptions(output_dir=str(d/'out'),cover=False,llm=False,
                    correct_level=0,font_embed='none',use_cache=False,illustrated_lesson=selection,**opts))

            result=run()
            self.assertTrue(result.success,result.message)
            self.assertTrue(result.epub_check['ok'])
            epub=Path(result.output_files['epub'])
            original=epub.read_bytes()
            with ZipFile(epub) as z:
                self.assertEqual(z.read('EPUB/images/illustrated-lesson.png'),blob)
                root=ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
                self.assertIn(b'.abf-illustrated-lesson',z.read('EPUB/style/main.css'))
            body=list(root.find(".//{*}div[@class='chapter-body']"))
            i=next(i for i,node in enumerate(body) if node.get('class')=='abf-illustrated-lesson')
            self.assertTrue(body[i-1].text.strip().startswith('下午的雨'))
            self.assertTrue(body[i+1].text.strip().startswith('我们继续'))
            fig,zones=body[i]
            img=fig.find('{*}img')
            self.assertEqual(img.get('src'),'images/illustrated-lesson.png')
            self.assertEqual(img.get('width'),'216')
            self.assertEqual(img.get('alt'),data['alt'])
            self.assertEqual(fig.find('{*}figcaption').text,data['caption'])
            self.assertEqual([section.find('{*}h2').text for section in zones],['一起读','给家长'])
            self.assertEqual([section.find('{*}p').text for section in zones],[data['child'],data['parent']])
            for invalid,kw in ((lesson,{'vertical':True}), (lesson,{'page_ornament':'segment'}),
                (replace(lesson,parent='Changed instruction.'),{}),
                (replace(lesson,figure=replace(lesson.figure,sha256='0'*64)),{})):
                self.assertFalse(run(invalid,**kw).success)
                self.assertEqual(epub.read_bytes(),original)
            src.write_text(sample('text').replace(data['parent'],'Intervening text.\n\n'+data['parent']),encoding='utf-8')
            self.assertFalse(run().success)
            self.assertEqual(epub.read_bytes(),original)
            book=BookSplit('Lesson',[Chapter(0,'Reading',data['child']+'\n'+data['parent'])])
            invalid=d/'missing'/'blocked.epub'
            with self.assertRaisesRegex(ValueError,'conflicts'):
                build_epub(book,str(invalid),illustrated_lesson=lesson,
                           font_plan=SimpleNamespace(files=[('images/illustrated-lesson.png',b'font')],licenses=[]))
            self.assertFalse(invalid.parent.exists())
