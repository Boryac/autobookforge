from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.core.magazine_feature import load_magazine_feature
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from test_inline_epub_figure import png


class FeatureDeskLayoutTest(unittest.TestCase):
    def test_real_feature_photo_and_native_single_reading_lane_do_not_reorder_text(self):
        self.assertEqual(normalize_style('特写'),'featuredesk')
        self.assertIn({'id':'featuredesk','label':'特写（候选）','file':'featuredesk.css'},style_choices())
        guide=Path('docs/FEATUREDESK-LAYOUT-CANDIDATE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(kind):
            return guide.split(fence+kind+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as temp:
            d=Path(temp)
            source=d/'feature.txt'
            source.write_text(sample('text'),encoding='utf-8')
            art=png((780,510))
            (d/'desk.png').write_bytes(art)
            manifest=d/'feature.json'
            manifest.write_text(sample('json').replace('DESK_PNG_SHA256',sha256(art).hexdigest()),encoding='utf-8')
            editorial=load_magazine_feature(manifest)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(style):
                return pipe.run(str(source),PipelineOptions(output_dir=str(d/style),style=style,cover=False,
                    correct_level=0,font_embed='none',use_cache=False,magazine_feature=editorial))
            feature,default=run('特写'),run('literary')
            for result in (feature,default):
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
            with ZipFile(feature.output_files['epub']) as candidate, ZipFile(default.output_files['epub']) as control:
                members=candidate.namelist()
                self.assertEqual(members,control.namelist())
                for name in ('EPUB/chap_0000.xhtml','EPUB/chap_0001.xhtml','EPUB/nav.xhtml',
                             'EPUB/images/magazine-feature.png'):
                    self.assertEqual(candidate.read(name),control.read(name))
                chapter=ET.fromstring(candidate.read('EPUB/chap_0000.xhtml'))
                head=chapter.find('{*}head')
                for link in head.findall("{*}link[@rel='stylesheet']"):
                    head.remove(link)
                before,article,after=list(chapter.find(".//*[@class='chapter-body']"))
                self.assertEqual(before.text,'编辑先在场边记下了当时的光线。')
                self.assertEqual(after.text,'专题写毕，作者把采访笔记另行存档。')
                header,figure,copy=list(article)
                self.assertEqual([el.text for el in header],[
                    editorial.kicker,editorial.headline,editorial.deck,editorial.byline])
                self.assertEqual(header[1].get('id'),article.get('aria-labelledby'))
                img=figure.find('{*}img')
                self.assertEqual(img.get('alt'),editorial.figure.alt)
                self.assertEqual(figure.findtext('{*}figcaption'),editorial.figure.caption)
                self.assertEqual(candidate.read('EPUB/'+img.get('src')),art)
                self.assertEqual([p.text for p in copy],list(editorial.body))
                plain=ET.fromstring(candidate.read('EPUB/chap_0001.xhtml'))
                self.assertIsNone(plain.find(".//*[@class='abf-magazine-feature']"))
                css=candidate.read('EPUB/style/main.css')
                for marker in (b'grid-template-columns: minmax(0, 5fr) minmax(0, 4fr)',
                               b'grid-column: 1 / -1',b'column-count: 1',
                               b'column-rule: none',b'object-fit: contain',b'break-inside: auto'):
                    self.assertTrue(marker in css,marker)
                self.assertNotIn(b'grid-template-columns: minmax(0, 5fr) minmax(0, 4fr)',
                                 control.read('EPUB/style/main.css'))
