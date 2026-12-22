from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class LargePrintLayoutTest(unittest.TestCase):
    def test_reflowable_candidate_packaged_without_changing_prose_or_navigation(self):
        self.assertEqual(normalize_style('大字'),'largeprint')
        self.assertIn({'id':'largeprint','label':'大字（候选）','file':'largeprint.css'},style_choices())
        guide=Path('docs/LARGEPRINT-LAYOUT-CANDIDATE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        manuscript=guide.split(fence+'text\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as temp:
            d=Path(temp)
            src=d/'reading.txt'
            src.write_text(manuscript,encoding='utf-8')
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(style):
                return pipe.run(str(src),PipelineOptions(output_dir=str(d/style),style=style,cover=False,
                    correct_level=0,font_embed='none',use_cache=False,page_ornament='none'))
            plain, large=run('minimal'),run('大字')
            for result in (plain,large):
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
            with ZipFile(plain.output_files['epub']) as base, ZipFile(large.output_files['epub']) as candidate:
                self.assertEqual(base.namelist(),candidate.namelist())
                for member in ('EPUB/chap_0000.xhtml','EPUB/chap_0001.xhtml','EPUB/nav.xhtml'):
                    self.assertEqual(candidate.read(member),base.read(member))
                for index,(title,first,second) in enumerate((
                    ('第一章 雨棚','雨停后，她把伞晾在门边。','傍晚，她到屋后看了一眼晾好的书页。'),
                    ('第二章 木窗','早晨进来的风吹动了纸条。','她把纸条折好，夹在书里。'),
                )):
                    ch=ET.fromstring(candidate.read(f'EPUB/chap_{index:04d}.xhtml'))
                    self.assertEqual(ch.findtext('.//{*}h1'),title)
                    body=ch.find(".//*[@class='chapter-body']")
                    self.assertEqual([p.text for p in body],[first,second])
                    html_elt=ch.attrib
                    self.assertEqual(html_elt.get('{http://www.w3.org/XML/1998/namespace}lang'),'zh-Hans')
                css=candidate.read('EPUB/style/main.css')
                for marker in (b'font-size: 137.5%',b'max-width: 31em',b'max-width: 23em',
                               b'line-height: 1.8',b'text-align: start',b'overflow-wrap: anywhere',
                               b'.chapter-body figcaption',b'color: CanvasText'):
                    self.assertIn(marker,css)
                self.assertNotIn(b'font-size: 137.5%',base.read('EPUB/style/main.css'))
                self.assertIn(b'content: none',candidate.read('EPUB/style/main.css'))
