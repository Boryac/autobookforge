from dataclasses import replace
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.reference_table import load_reference_table
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AuthoredReferenceTableEpubTest(unittest.TestCase):
    def test_real_guide_table_semantics_and_stale_refusal(self):
        guide=Path('docs/AUTHORED-REFERENCE-TABLE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(k):
            return guide.split(fence+k+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            source=d/'field-notes.txt'
            text=sample('text')
            source.write_text(text,encoding='utf-8')
            manifest=d/'table.json'
            manifest.write_text(sample('json'),encoding='utf-8')
            data=json.loads(sample('json'))
            selected=load_reference_table(manifest)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(table=selected,**opts):
                return pipe.run(str(source),PipelineOptions(output_dir=str(d/'out'),cover=False,llm=False,
                    correct_level=0,font_embed='none',use_cache=False,reference_table=table,**opts))

            result=run()
            self.assertTrue(result.success,result.message)
            artifact=Path(result.output_files['epub'])
            frozen=artifact.read_bytes()
            self.assertTrue(result.epub_check['ok'])
            with ZipFile(artifact) as z:
                chapter=ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
                self.assertIn(b'overflow-wrap: anywhere',z.read('EPUB/style/main.css'))
            body=list(chapter.find(".//{*}div[@class='chapter-body']"))
            i=next(i for i,e in enumerate(body) if e.tag.endswith('}table'))
            table=body[i]
            self.assertTrue(body[i-1].text.strip().startswith('下午的雨'))
            self.assertTrue(body[i+1].text.strip().startswith('我们继续'))
            self.assertEqual(table.find('{*}caption').text,data['caption'])
            self.assertEqual([(h.get('scope'),h.text) for h in table.findall('{*}thead/{*}tr/{*}th')],
                             [('col',s) for s in data['header']])
            for tr,(label,value) in zip(table.findall('{*}tbody/{*}tr'),data['rows'],strict=True):
                self.assertEqual((tr[0].get('scope'),tr[0].text,tr[1].text),('row',label,value))
            self.assertFalse(run(vertical=True).success)
            self.assertFalse(run(page_ornament='segment').success)
            self.assertFalse(run(replace(selected,rows=tuple(reversed(selected.rows)))).success)
            block='\n\n'.join((selected.caption,*(' | '.join(row) for row in (selected.header,*selected.rows))))
            source.write_text(text+'\n\n'+block,encoding='utf-8')
            self.assertFalse(run().success)
            self.assertEqual(artifact.read_bytes(),frozen)
            manifest.write_text('{"chapter_index":0,"chapter_index":1}',encoding='utf-8')
            with self.assertRaisesRegex(ValueError,'Duplicate'):
                load_reference_table(manifest)


    def test_packed_long_ascii_in_both_columns_remains_exact_plain_text(self):
        from autobookforge.core.epub_builder import build_epub
        from autobookforge.core.reference_table import ReferenceTable
        from autobookforge.core.splitter import BookSplit, Chapter

        first = "W" * 110
        second = "Q" * 105 + "<&"
        chars = (first, second)
        spec = ReferenceTable(0, "Ordinary", ("Left", "Right"), (chars,))
        chap = Chapter(0, "Fixture", "Ordinary\nLeft | Right\n" + " | ".join(chars))
        with TemporaryDirectory() as scratch:
            epub = Path(scratch) / "long.epub"
            build_epub(BookSplit("Fixture", [chap]), str(epub), reference_table=spec)
            with ZipFile(epub) as z:
                chapter = ET.fromstring(z.read("EPUB/chap_0000.xhtml"))
            table = chapter.find(".//{*}table")
            row = list(table.find("{*}tbody/{*}tr"))
            for cell, value in zip(row, chars, strict=True):
                self.assertEqual("".join(cell.itertext()), value)
                self.assertTrue(cell.findall("{*}wbr"))
                self.assertIsNone(cell.find("{*}a"))
            self.assertIsNone(table.find(".//{*}thead//{*}wbr"))
