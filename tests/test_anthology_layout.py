from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AnthologyLayoutTest(unittest.TestCase):
    def test_native_volume_chapter_section_and_exact_toc_survive_geometry_change(self):
        self.assertEqual(normalize_style('选集'),'anthology')
        self.assertIn({'id':'anthology','label':'选集（候选）','file':'anthology.css'},style_choices())
        guide=Path('docs/ANTHOLOGY-LAYOUT-CANDIDATE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        sample=guide.split(fence+'text\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as temp:
            d=Path(temp)
            manuscript=d/'anthology.txt'
            manuscript.write_text(sample,encoding='utf-8')
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(style):
                return pipe.run(str(manuscript),PipelineOptions(output_dir=str(d/style),style=style,
                    cover=False,correct_level=0,font_embed='none',use_cache=False))
            anthology,standard=run('选集'),run('literary')
            for result in (anthology,standard):
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
            with ZipFile(anthology.output_files['epub']) as rendered, ZipFile(standard.output_files['epub']) as control:
                self.assertEqual(rendered.namelist(),control.namelist())
                self.assertEqual(rendered.read('EPUB/nav.xhtml'),control.read('EPUB/nav.xhtml'))
                chapter_names=[name for name in rendered.namelist() if name.startswith('EPUB/chap_') and name.endswith('.xhtml')]
                self.assertGreaterEqual(len(chapter_names),6)
                source_rows=[]
                classes=[]
                titles=[]
                for name in chapter_names:
                    data=rendered.read(name)
                    self.assertEqual(data,control.read(name))
                    doc=ET.fromstring(data)
                    head=doc.find('{*}head')
                    for link in head.findall("{*}link[@rel='stylesheet']"):
                        head.remove(link)
                    wrap=doc.find('.//{*}body/{*}div')
                    heading,body=list(wrap)
                    cls=heading.get('class').split()[0]
                    self.assertEqual(heading.tag.rsplit('}',1)[-1],'h2' if cls=='section-title' else 'h1')
                    classes.append(cls)
                    titles.append(heading.text)
                    source_rows.extend(p.text for p in body.findall('{*}p'))
                self.assertEqual(classes,['volume-title','chapter-title','section-title','chapter-title',
                                          'volume-title','chapter-title'])
                self.assertIn('第一卷 近山',titles)
                self.assertIn('第二卷 向海',titles)
                self.assertTrue(any('窗边' in title for title in titles))
                orig=[line for line in sample.splitlines() if line.strip() and line.endswith('。')]
                self.assertEqual(source_rows,orig)
                nav=ET.fromstring(rendered.read('EPUB/nav.xhtml'))
                toc=next(node for node in nav.findall(".//{*}nav")
                         if node.get("{http://www.idpf.org/2007/ops}type")=="toc")
                self.assertIn('第一卷 近山',''.join(toc.itertext()))
                self.assertIn('第二卷 向海',''.join(toc.itertext()))
                self.assertTrue(toc.findall('.//{*}ol/{*}li/{*}ol'))
                css=rendered.read('EPUB/style/main.css')
                for marker in (b'.chapter-body {',b'max-width: 36em',b'h1.volume-title ~ .chapter-body',
                               b'max-width: 24em',b'h2.section-title ~ .chapter-body',b'max-width: 30em',
                               b'margin-inline-start: auto',b'@media screen and (min-width: 46em)'):
                    self.assertTrue(marker in css,marker)
                self.assertNotIn(b'h1.volume-title ~ .chapter-body',control.read('EPUB/style/main.css'))
