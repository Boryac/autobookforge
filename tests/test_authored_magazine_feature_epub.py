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
from autobookforge.core.magazine_feature import load_magazine_feature
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from test_inline_epub_figure import png


class MagazineFeatureEpubTest(unittest.TestCase):
    def test_guide_exact_live_feature_and_whole_pinned_photo(self):
        g=Path('docs/AUTHORED-MAGAZINE-FEATURE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(k):
            return g.split(fence+k+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            src=d/'feature.txt'
            text=sample('text')
            src.write_text(text,encoding='utf-8')
            bitmap=png((900,420))
            data=json.loads(sample('json').replace('PNG_SHA256',sha256(bitmap).hexdigest()))
            (d/data['png']).write_bytes(bitmap)
            mf=d/'feature.json'
            mf.write_text(json.dumps(data),encoding='utf-8')
            spec=load_magazine_feature(mf)
            pipeline=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(selection=spec,**opts):
                return pipeline.run(str(src),PipelineOptions(output_dir=str(d/'out'),cover=False,llm=False,
                    correct_level=0,font_embed='none',use_cache=False,magazine_feature=selection,**opts))
            result=run()
            self.assertTrue(result.success,result.message)
            self.assertTrue(result.epub_check['ok'])
            artifact=Path(result.output_files['epub'])
            exact=artifact.read_bytes()
            with ZipFile(artifact) as z:
                self.assertEqual(z.read('EPUB/images/magazine-feature.png'),bitmap)
                cs=z.read('EPUB/style/main.css')
                self.assertIn(b'column-count: 2',cs)
                self.assertIn(b'object-fit: contain',cs)
                chapter=ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
            doc=list(chapter.find(".//{*}div[@class='chapter-body']"))
            i=next(i for i,p in enumerate(doc) if p.get('class')=='abf-magazine-feature')
            self.assertTrue(doc[i-1].text.strip().startswith('这份刊物'))
            self.assertTrue(doc[i+1].text.strip().startswith('原刊正文'))
            head,fig,body=doc[i]
            self.assertEqual([x.text for x in head],[data[k] for k in ('kicker','headline','deck','byline')])
            self.assertEqual([p.text for p in body],data['body'])
            self.assertEqual(fig.find('{*}img').get('alt'),data['alt'])
            self.assertEqual(fig.find('{*}img').get('width'),'216')
            self.assertEqual(fig.find('{*}figcaption').text,data['caption'])
            self.assertFalse(run(replace(spec,byline='Changed')).success)
            self.assertFalse(run(replace(spec,figure=replace(spec.figure,sha256='0'*64))).success)
            self.assertFalse(run(vertical=True).success)
            self.assertFalse(run(page_ornament='segment').success)
            self.assertEqual(artifact.read_bytes(),exact)
            second_body='\n'.join((spec.kicker,spec.headline,spec.deck,spec.byline,*spec.body))
            src.write_text(text+'\n\n'+second_body,encoding='utf-8')
            self.assertFalse(run().success)
            self.assertEqual(artifact.read_bytes(),exact)
            root=BookSplit('Feature',[Chapter(0,'Magazine',second_body)])
            missing=d/'missing'/'blocked.epub'
            with self.assertRaisesRegex(ValueError,'conflicts'):
                build_epub(root,str(missing),magazine_feature=spec,
                           font_plan=SimpleNamespace(files=[('images/magazine-feature.png',b'font')],licenses=[]))
            self.assertFalse(missing.parent.exists())
