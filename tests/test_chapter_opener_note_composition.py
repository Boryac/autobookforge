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


class ChapterOpenerNoteTest(unittest.TestCase):
    def test_same_chapter_pipeline_keeps_slots_and_refuses_stale_inputs(self):
        guide = Path('docs/CHAPTER-OPENER-FIGURE.md').read_text(encoding='utf-8')
        fence = chr(96) * 3
        def extract(k):
            return guide.split(fence + k + '\n', 1)[1].split('\n' + fence, 1)[0]
        with TemporaryDirectory() as scratch:
            d = Path(scratch)
            source = d / 'source.txt'
            manuscript = extract('text')
            source.write_text(manuscript, encoding='utf-8')
            target = next(line for line in manuscript.splitlines() if line.startswith('风把旧木牌'))
            raster = png((900, 420))
            fields = json.loads(extract('json').replace('PNG_SHA256', sha256(raster).hexdigest()))
            (d / fields['png']).write_bytes(raster)
            manifest = d / 'opener.json'
            manifest.write_text(json.dumps(fields), encoding='utf-8')
            opener = load_inline_figure(manifest)
            note = ScholarlyNote(0, target, '1', 'Example authored note.')
            pipe = AutoBookPipeline(cache_dir=str(d / 'cache'))
            def run(art=opener, evidence=note):
                return pipe.run(str(source), PipelineOptions(output_dir=str(d / 'out'), cover=False,
                    correct_level=0, llm=False, font_embed='none', use_cache=False,
                    inline_figure=art, scholarly_note=evidence))

            result = run()
            self.assertTrue(result.success, result.message)
            epub = Path(result.output_files['epub'])
            before = epub.read_bytes()
            with ZipFile(epub) as z:
                self.assertEqual(z.read('EPUB/images/figure-001.png'), raster)
                chapter = ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
            wrapper = chapter.find('.//{*}body/{*}div')
            self.assertEqual([e.tag.split('}')[-1] for e in wrapper], ['h1', 'figure', 'div'])
            self.assertEqual(wrapper[1].find('{*}img').get('width'), '216')
            self.assertEqual(wrapper[1].find('{*}figcaption').text, fields['caption'])
            prose = wrapper[2]
            ref = prose.find(".//{*}a[@id='abf-note-ref-001']")
            dest = prose[-1]
            self.assertEqual(ref.get('href'), '#' + dest.get('id'))
            self.assertEqual(dest.find('.//{*}a').get('href'), '#' + ref.get('id'))
            for kwargs in (
                {'art': replace(opener, chapter_title='Stale')},
                {'art': replace(opener, sha256='0' * 64)},
                {'art': replace(opener, chapter_title=None, after_paragraph=target)},
                {'evidence': replace(note, paragraph='Stale note target.')},
            ):
                self.assertFalse(run(**kwargs).success)
                self.assertEqual(epub.read_bytes(), before)

    def test_same_row_number_in_different_chapters_is_independent(self):
        from autobookforge.core.chapter_figure import InlineFigureSpec
        raster = png((30, 16))
        opener = InlineFigureSpec(0, None, raster, sha256(raster).hexdigest(), 'Detail', 'Sample caption.',
                                  chapter_title='Opener')
        note = ScholarlyNote(1, 'Second chapter body.', '1', 'Author note.')
        book = BookSplit('Fixture', [Chapter(0, 'Opener', 'First chapter body.'),
                                     Chapter(1, 'Second', 'Second chapter body.')])
        with TemporaryDirectory() as scratch:
            path = Path(scratch) / 'composed.epub'
            build_epub(book, str(path), inline_figure=opener, scholarly_note=note)
            with ZipFile(path) as z:
                first = z.read('EPUB/chap_0000.xhtml')
                second = z.read('EPUB/chap_0001.xhtml')
            self.assertIn(b'images/figure-001.png', first)
            self.assertNotIn(b'abf-note-', first)
            self.assertIn(b'abf-note-ref-001', second)
            self.assertNotIn(b'images/figure-001.png', second)
