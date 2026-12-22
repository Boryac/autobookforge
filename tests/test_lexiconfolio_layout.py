from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_glossary import load_authored_glossary
from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class LexiconFolioLayoutTest(unittest.TestCase):
    def test_appendix_layout_preserves_native_definition_and_reading_references(self):
        self.assertEqual(normalize_style('词目'),'lexiconfolio')
        self.assertIn({'id':'lexiconfolio','label':'词目（候选）','file':'lexiconfolio.css'},style_choices())
        guide=Path('docs/LEXICONFOLIO-LAYOUT-CANDIDATE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(kind):
            return guide.split(fence+kind+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as temp:
            d=Path(temp)
            manuscript=d/'notes.txt'
            manuscript.write_text(sample('text'),encoding='utf-8')
            manifest=d/'glossary.json'
            manifest.write_text(sample('json'),encoding='utf-8')
            glossary=load_authored_glossary(manifest)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(style):
                return pipe.run(str(manuscript),PipelineOptions(output_dir=str(d/style),style=style,cover=False,
                    correct_level=0,font_embed='none',use_cache=False,authored_glossary=glossary))
            study,standard=run('词目'),run('literary')
            for result in (study,standard):
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
            with ZipFile(study.output_files['epub']) as styled, ZipFile(standard.output_files['epub']) as plain:
                self.assertEqual(styled.namelist(),plain.namelist())
                for name in ('EPUB/chap_0000.xhtml','EPUB/chap_0001.xhtml','EPUB/abf-glossary.xhtml','EPUB/nav.xhtml'):
                    self.assertEqual(styled.read(name),plain.read(name))
                leaf=ET.fromstring(styled.read('EPUB/abf-glossary.xhtml'))
                for link in leaf.findall(".//{*}link[@rel='stylesheet']"):
                    leaf.find('{*}head').remove(link)
                terms=list(leaf.find('.//{*}dl'))
                self.assertEqual([el.tag.rsplit('}',1)[-1] for el in terms],['dt','dd']*len(glossary.entries))
                for i,entry in enumerate(glossary.entries):
                    term,definition=terms[i*2:i*2+2]
                    self.assertEqual(term.text,entry.term)
                    self.assertEqual(definition.findtext('{*}p'),entry.definition)
                    back=definition.findall('.//{*}ul/{*}li/{*}a')
                    self.assertEqual(len(back),len(entry.references))
                    for anchor,source in zip(back,entry.references):
                        member,ref=anchor.get('href').split('#')
                        self.assertEqual(member,f'chap_{source.chapter_index:04d}.xhtml')
                        chapter=ET.fromstring(styled.read('EPUB/'+member))
                        selected=next(p for p in chapter.findall(".//*[@class='chapter-body']/{*}p")
                                      if ''.join(p.itertext())==source.paragraph)
                        link=selected.find('{*}a')
                        self.assertEqual(link.text,entry.term)
                        self.assertEqual(link.get('id'),ref)
                        self.assertEqual(link.get('href'),'abf-glossary.xhtml#'+term.get('id'))
                first=ET.fromstring(styled.read('EPUB/chap_0000.xhtml'))
                untouched=next(p for p in first.findall(".//*[@class='chapter-body']/{*}p")
                               if p.text=='这里再次提到潮线，但这段并不是作者选中的注释位置。')
                self.assertIsNone(untouched.find('{*}a'))
                package=ET.fromstring(styled.read('EPUB/content.opf'))
                self.assertEqual(package.find('{*}spine')[-1].get('idref'),'abf_glossary')
                css=styled.read('EPUB/style/main.css')
                for marker in (b'max-width: 35em',b'grid-template-columns: minmax(7em, 1fr) minmax(0, 3fr)',
                               b'grid-column: 2',b'.abf-glossary > dl > dt:target + dd',b'outline-offset: .18em'):
                    self.assertTrue(marker in css,marker)
                self.assertNotIn(b'grid-template-columns: minmax(7em, 1fr) minmax(0, 3fr)',
                                 plain.read('EPUB/style/main.css'))
