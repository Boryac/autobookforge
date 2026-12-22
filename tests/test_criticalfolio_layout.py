from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.core.scholarly_note_manifest import load_scholarly_note
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class CriticalFolioLayoutTest(unittest.TestCase):
    def test_note_apparatus_style_preserves_original_linked_chapter_end_semantics(self):
        self.assertEqual(normalize_style('笺注'),'criticalfolio')
        self.assertIn({'id':'criticalfolio','label':'笺注（候选）','file':'criticalfolio.css'},style_choices())
        docs=Path('docs/CRITICALFOLIO-LAYOUT-CANDIDATE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(kind):
            return docs.split(fence+kind+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as temp:
            d=Path(temp)
            source=d/'ledger.txt'
            source.write_text(sample('text'),encoding='utf-8')
            note_file=d/'note.json'
            note_file.write_text(sample('json'),encoding='utf-8')
            note=load_scholarly_note(note_file)
            pipeline=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(style):
                return pipeline.run(str(source),PipelineOptions(output_dir=str(d/style),style=style,
                    cover=False,correct_level=0,font_embed='none',use_cache=False,scholarly_note=note))
            critical,base=run('笺注'),run('guoxue')
            for result in (critical,base):
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
            with ZipFile(critical.output_files['epub']) as candidate, ZipFile(base.output_files['epub']) as control:
                self.assertEqual(candidate.namelist(),control.namelist())
                for name in ('EPUB/chap_0000.xhtml','EPUB/chap_0001.xhtml','EPUB/nav.xhtml'):
                    self.assertEqual(candidate.read(name),control.read(name))
                first=ET.fromstring(candidate.read('EPUB/chap_0000.xhtml'))
                self.assertEqual(first.findtext('.//{*}h1'),'第一章 潮痕')
                head=first.find('{*}head')
                for link in head.findall("{*}link[@rel='stylesheet']"):
                    head.remove(link)
                anchor,prose,last,aside=list(first.find(".//*[@class='chapter-body']"))
                self.assertEqual(anchor.text,note.paragraph+' ')
                self.assertEqual(prose.text,'两条记载并不互相替代。')
                self.assertEqual(last.text,'后来的整理者保留了原表中的日期格式。')
                forward=anchor.find('.//{*}a')
                back=aside.find(".//{*}a[@class='footnote-back']")
                self.assertEqual(forward.get('role'),'doc-noteref')
                self.assertEqual(forward.text,note.label)
                self.assertEqual(aside.get('role'),'doc-footnote')
                self.assertEqual(forward.get('href'),'#'+aside.get('id'))
                self.assertEqual(back.get('href'),'#'+forward.get('id'))
                self.assertIn(note.note,''.join(aside.itertext()))
                second=ET.fromstring(candidate.read('EPUB/chap_0001.xhtml'))
                self.assertIsNone(second.find(".//{*}aside[@role='doc-footnote']"))
                css=candidate.read('EPUB/style/main.css')
                for marker in (b'.chapter-body:has(> aside.footnote[role="doc-footnote"])',
                               b'grid-template-columns: minmax(0, 3fr) minmax(11em, 1.5fr)',
                               b'grid-column: 2', b'min-width: 46em', b'max-width: 35em', b'outline-offset: .18em'):
                    self.assertTrue(marker in css,marker)
                self.assertNotIn(b'grid-template-columns: minmax(0, 3fr) minmax(11em, 1.5fr)',
                                 control.read('EPUB/style/main.css'))
