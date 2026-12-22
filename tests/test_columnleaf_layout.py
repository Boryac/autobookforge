from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.core.scholarly_note_manifest import load_scholarly_note
from autobookforge.core.verse_manifest import load_authored_verse
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class ColumnLeafLayoutTest(unittest.TestCase):
    def test_vertical_logical_geometry_does_not_change_native_stanza_or_note(self):
        self.assertEqual(normalize_style('竖笺'),'columnleaf')
        self.assertIn({'id':'columnleaf','label':'竖笺（候选）','file':'columnleaf.css'},style_choices())
        docs=Path('docs/COLUMNLEAF-LAYOUT-CANDIDATE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(kind,index=0):
            return docs.split(fence+kind+'\n')[index+1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as temp:
            root=Path(temp)
            source=root/'gathas.txt'
            source.write_text(sample('text'),encoding='utf-8')
            verse=root/'verse.json'
            note=root/'note.json'
            verse.write_text(sample('json'),encoding='utf-8')
            note.write_text(sample('json',1),encoding='utf-8')
            v=load_authored_verse(verse)
            n=load_scholarly_note(note)
            pipe=AutoBookPipeline(cache_dir=str(root/'cache'))
            def run(style,vertical,folder):
                return pipe.run(str(source),PipelineOptions(output_dir=str(root/folder),style=style,
                    page_ornament='none',vertical=vertical,correct_level=0,cover=False,font_embed='none',
                    use_cache=False,authored_verse=v,scholarly_note=n))
            treatment,base,horizontal=run('竖笺',True,'styled'),run('guoxue',True,'control'),run('竖笺',False,'horizontal')
            for result in (treatment,base,horizontal):
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
            with ZipFile(treatment.output_files['epub']) as styled, ZipFile(base.output_files['epub']) as original:
                self.assertEqual(styled.namelist(),original.namelist())
                for member in ('EPUB/chap_0000.xhtml','EPUB/chap_0001.xhtml','EPUB/nav.xhtml'):
                    self.assertEqual(styled.read(member),original.read(member))
                opf=ET.fromstring(styled.read('EPUB/content.opf'))
                self.assertEqual(opf.find('{*}spine').get('page-progression-direction'),'rtl')
                css=styled.read('EPUB/style/main.css')
                for marker in (b'@supports (writing-mode: vertical-rl)',b'max-inline-size: min(30em, calc(100vh - 2.4rem))',
                               b'.abf-vertical .authored-verse',b'padding-inline-start: .8em',
                               b'text-indent: -.8em',b'border-block-start: double currentColor'):
                    self.assertTrue(marker in css,marker)
                self.assertNotIn(b'max-inline-size: min(30em, calc(100vh - 2.4rem))',original.read('EPUB/style/main.css'))
                self.assertIn(b'writing-mode: vertical-rl',styled.read('EPUB/style/typography.css'))
                doc=ET.fromstring(styled.read('EPUB/chap_0000.xhtml'))
                head=doc.find('{*}head')
                for style in head.findall("{*}link[@rel='stylesheet']"):
                    head.remove(style)
                wrap=doc.find('.//{*}body/{*}div')
                self.assertIn('abf-vertical',wrap.get('class').split())
                title,body=list(wrap)
                self.assertEqual(title.text,'第一章 寒灯')
                anchor,poem,closing,apparatus=list(body)
                self.assertEqual(anchor.text,n.paragraph+' ')
                self.assertEqual(closing.text,'后来把这些诗句和原书一起归档。')
                self.assertEqual([[el.text for el in stanza.findall('{*}span')] for stanza in poem],
                                 [list(stanza) for stanza in v.stanzas])
                self.assertEqual([len(stanza.findall('{*}br')) for stanza in poem],[1,1])
                self.assertEqual(anchor.find('.//{*}a').get('href'),'#'+apparatus.get('id'))
                self.assertEqual(apparatus.find('.//{*}a').get('href'),'#'+anchor.find('.//{*}a').get('id'))
                self.assertIn(n.note,''.join(apparatus.itertext()))
            with ZipFile(horizontal.output_files['epub']) as hz:
                self.assertNotIn(b'writing-mode: vertical-rl',hz.read('EPUB/style/typography.css'))
                self.assertIsNone(ET.fromstring(hz.read('EPUB/content.opf')).find('{*}spine').get('page-progression-direction'))
                self.assertNotIn(b'abf-vertical',hz.read('EPUB/chap_0000.xhtml'))
