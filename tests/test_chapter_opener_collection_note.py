from dataclasses import replace
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.scholarly_note import ScholarlyNote
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from test_inline_epub_figure import png


class ChapterOpenerCollectionNoteTest(unittest.TestCase):
    def test_all_openers_share_book_with_exact_note_while_mixed_stays_blocked(self):
        guide = Path('docs/CHAPTER-OPENER-FIGURE.md').read_text(encoding='utf-8')
        fence = chr(96) * 3
        def sample(k):
            return guide.split(fence + k + '\n', 1)[1].split('\n' + fence, 1)[0]
        text = sample('text')
        first_body = next(line for line in text.splitlines() if line.startswith('风把旧木牌'))
        second_title = '第二章 归岸'
        second_body = text.splitlines()[-1]
        with TemporaryDirectory() as scratch:
            d = Path(scratch)
            src = d / 'source.txt'
            src.write_text(text, encoding='utf-8')
            rasters = (png((900, 420)), png((600, 400)))
            first = json.loads(sample('json').replace('PNG_SHA256',sha256(rasters[0]).hexdigest()))
            second = dict(chapter_index=1, chapter_title=second_title, placement='chapter_opener',
                          png='other.png', sha256=sha256(rasters[1]).hexdigest(),
                          alt='Second shoreline detail.', caption='Second caption.')
            for row, blob in zip((first, second), rasters):
                (d / row['png']).write_bytes(blob)
            manifest = d / 'assets.json'
            def select(last):
                manifest.write_text(json.dumps({'schema':'autobookforge.chapter-figures.v1','figures':[last,first]}),
                                    encoding='utf-8')
                return load_inline_figure(manifest)
            images = select(second)
            note = ScholarlyNote(0, first_body, '[1]', 'An authored note.')
            pipe = AutoBookPipeline(cache_dir=str(d / 'cache'))
            def run(figures, selection):
                return pipe.run(str(src), PipelineOptions(output_dir=str(d / 'out'), cover=False, llm=False,
                    correct_level=0, font_embed='none', use_cache=False, inline_figure=figures, scholarly_note=selection))

            result = run(images,note)
            self.assertTrue(result.success,result.message)
            artifact = Path(result.output_files['epub'])
            original = artifact.read_bytes()
            with ZipFile(artifact) as z:
                for i, blob in enumerate(rasters):
                    self.assertEqual(z.read(f'EPUB/images/figure-{i+1:03d}.png'),blob)
                    rendered=ET.fromstring(z.read(f'EPUB/chap_{i:04d}.xhtml')).find('.//{*}body/{*}div')
                    self.assertEqual([node.tag.split('}')[-1] for node in rendered], ['h1','figure','div'])
                    self.assertEqual(rendered[1].find('{*}img').get('width'),'216')
                    if i == 0:
                        body=rendered[2]
                        link=body.find(".//{*}a[@id='abf-note-ref-001']")
                        self.assertEqual(link.get('href'),'#'+body[-1].get('id'))
                        self.assertEqual(body[-1].find('.//{*}a').get('href'),'#'+link.get('id'))
                    else:
                        self.assertIsNone(rendered.find('.//{*}aside'))
            mixed={k:v for k,v in second.items() if k not in {'placement','chapter_title'}}
            mixed['after_paragraph']=second_body
            mixed_images=select(mixed)
            for figures, selection in ((mixed_images,note),(select({**second,'chapter_title':'Stale'}),note),
                                       (images,replace(note,paragraph='Changed'))):
                self.assertFalse(run(figures,selection).success)
                self.assertEqual(artifact.read_bytes(),original)

            third_body='The publisher supplied a separate paragraph.'
            book=BookSplit('Fixture',[Chapter(0,first['chapter_title'],first_body),
                                      Chapter(1,second_title,second_body),Chapter(2,'Third',third_body)])
            separate=d/'separate.epub'
            build_epub(book,str(separate),inline_figure=images,
                       scholarly_note=replace(note,chapter_index=2,paragraph=third_body))
            with ZipFile(separate) as z:
                for i in (0,1):
                    payload=z.read(f'EPUB/chap_{i:04d}.xhtml')
                    self.assertIn(b'images/figure-',payload)
                    self.assertNotIn(b'abf-note-ref-',payload)
                third=z.read('EPUB/chap_0002.xhtml')
                self.assertIn(b'abf-note-ref-',third)
                self.assertNotIn(b'images/figure-',third)
            invalid=d/'mixed'/'blocked.epub'
            with self.assertRaisesRegex(ValueError,'after a paragraph'):
                build_epub(book,str(invalid),inline_figure=mixed_images,scholarly_note=note)
            self.assertFalse(invalid.parent.exists())
