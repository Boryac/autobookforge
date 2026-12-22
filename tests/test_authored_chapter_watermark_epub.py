from dataclasses import replace
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.chapter_watermark import WATERMARK_PATH, load_chapter_watermark
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.scholarly_note import ScholarlyNote
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from test_inline_epub_figure import png


class AuthoredChapterWatermarkEpubTest(unittest.TestCase):
    def test_real_package_decoration_never_replaces_live_title_credit_or_body(self):
        guide=Path('docs/CHAPTER-OPENER-FIGURE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        text=guide.split(fence+'text\n',1)[1].split('\n'+fence,1)[0]
        title='第一章 潮线'
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            source=d/'opening.txt'
            source.write_text(text,encoding='utf-8')
            blob=png((900,420))
            fields=dict(chapter_index=0,chapter_title=title,png='asset.png',sha256=sha256(blob).hexdigest(),
                        credit='作者自制纹样 <留白> & 不含正文')
            (d/'asset.png').write_bytes(blob)
            manifest=d/'watermark.json'
            manifest.write_text(json.dumps(fields),encoding='utf-8')
            spec=load_chapter_watermark(manifest)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(watermark,output='out',**kw):
                return pipe.run(str(source),PipelineOptions(output_dir=str(d/output),cover=False,llm=False,
                    correct_level=0,font_embed='none',use_cache=False,chapter_watermark=watermark,**kw))

            result=run(spec)
            self.assertTrue(result.success,result.message)
            self.assertTrue(result.epub_check['ok'])
            artifact=Path(result.output_files['epub'])
            exact=artifact.read_bytes()
            with ZipFile(artifact) as z:
                self.assertEqual(z.read('EPUB/'+WATERMARK_PATH),blob)
                css=z.read('EPUB/style/main.css').decode('utf-8')
                self.assertEqual(css.count('../'+WATERMARK_PATH),1)
                self.assertNotIn(fields['credit'],css)
                self.assertNotIn('asset.png',css)
                first=ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
                second=ET.fromstring(z.read('EPUB/chap_0001.xhtml'))
                package=ET.fromstring(z.read('EPUB/content.opf'))
            header=first.find(".//{*}header[@class='abf-chapter-watermark']")
            self.assertEqual(header.find('{*}h1').text,title)
            self.assertEqual(header.find("{*}p[@class='abf-watermark-credit']").text,fields['credit'])
            self.assertIsNone(header.find('.//{*}img'))
            outer=first.find('.//{*}body/{*}div')
            self.assertEqual([node.tag.split('}')[-1] for node in outer],['header','div'])
            self.assertTrue(outer[1].find('{*}p').text.strip().startswith('清晨'))
            self.assertIsNone(second.find(".//{*}header[@class='abf-chapter-watermark']"))
            self.assertEqual(package.find(".//{*}item[@id='chapter_watermark']").get('href'),WATERMARK_PATH)
            for w,opts in ((replace(spec,chapter_title='changed'),{}),(replace(spec,sha256='0'*64),{}),
                           (spec,{'vertical':True}),(spec,{'page_ornament':'segment'}),
                           (spec,{'scholarly_note':ScholarlyNote(0,'Synthetic.','1','Other author layout.')})):
                self.assertFalse(run(w,**opts).success)
                self.assertEqual(artifact.read_bytes(),exact)
            duplicate=BookSplit('Duplicate headings',[Chapter(0,title,'First.'),Chapter(1,title,'Second.')])
            with self.assertRaises(ValueError):
                build_epub(duplicate,str(artifact),chapter_watermark=spec)
            self.assertEqual(artifact.read_bytes(),exact)
            missing=d/'missing'/'blocked.epub'
            one=BookSplit('One',[Chapter(0,title,'First.')])
            with self.assertRaisesRegex(ValueError,'conflicts'):
                build_epub(one,str(missing),chapter_watermark=spec,
                           font_plan=SimpleNamespace(files=[(WATERMARK_PATH,b'font')],licenses=[]))
            self.assertFalse(missing.parent.exists())
            ordinary=run(None,output='plain')
            self.assertTrue(ordinary.success,ordinary.message)
            with ZipFile(ordinary.output_files['epub']) as z:
                self.assertNotIn('EPUB/'+WATERMARK_PATH,z.namelist())
                self.assertNotIn(b'abf-chapter-watermark',z.read('EPUB/style/main.css'))
                self.assertNotIn(b'abf-chapter-watermark',z.read('EPUB/chap_0000.xhtml'))
