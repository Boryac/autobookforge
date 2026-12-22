from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.scholarly_note import ScholarlyNote
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from test_inline_epub_figure import png


class ChapterFigureCollectionEpubTest(unittest.TestCase):
    def test_real_two_chapter_book_pins_sorted_assets_and_preserves_legacy_positions(self):
        guide = Path('docs/CHAPTER-OPENER-FIGURE.md').read_text(encoding='utf-8')
        fence = chr(96) * 3
        def sample(k):
            return guide.split(fence + k + '\n', 1)[1].split('\n' + fence, 1)[0]
        source_text = sample('text')
        second_body = source_text.splitlines()[-1]
        with TemporaryDirectory() as scratch:
            d = Path(scratch)
            src = d / 'source.txt'
            src.write_text(source_text, encoding='utf-8')
            made = (png((900, 420)), png((600, 400)))
            opening = json.loads(sample('json').replace('PNG_SHA256', sha256(made[0]).hexdigest()))
            inline = dict(chapter_index=1, after_paragraph=second_body, png='next.png',
                          sha256=sha256(made[1]).hexdigest(), alt='Second map detail', caption='Second map caption.')
            for row, blob in zip((opening, inline), made):
                (d / row['png']).write_bytes(blob)
            manifest = d / 'assets.json'
            def selection(*rows):
                manifest.write_text(json.dumps({'schema':'autobookforge.chapter-figures.v1', 'figures':list(rows)}),
                                    encoding='utf-8')
                return load_inline_figure(manifest)
            pipe = AutoBookPipeline(cache_dir=str(d / 'cache'))
            def run(images, **kw):
                return pipe.run(str(src), PipelineOptions(output_dir=str(d / 'out'), cover=False, llm=False,
                                correct_level=0, font_embed='none', use_cache=False, inline_figure=images, **kw))
            images = selection(inline, opening)
            result = run(images)
            self.assertTrue(result.success, result.message)
            artifact = Path(result.output_files['epub'])
            frozen = artifact.read_bytes()
            def inspect():
                with ZipFile(artifact) as z:
                    self.assertEqual(z.read('EPUB/images/figure-001.png'), made[0])
                    self.assertEqual(z.read('EPUB/images/figure-002.png'), made[1])
                    package = ET.fromstring(z.read('EPUB/content.opf'))
                    members = [(item.get('id'), item.get('href')) for item in package.findall('.//{*}manifest/{*}item')
                               if item.get('media-type') == 'image/png']
                    self.assertEqual(members, [('chapter_figure_001','images/figure-001.png'),
                                               ('chapter_figure_002','images/figure-002.png')])
                    one = ET.fromstring(z.read('EPUB/chap_0000.xhtml')).find('.//{*}body/{*}div')
                    two = ET.fromstring(z.read('EPUB/chap_0001.xhtml')).find(".//{*}div[@class='chapter-body']")
                self.assertEqual([node.tag.split('}')[-1] for node in one], ['h1','figure','div'])
                self.assertEqual([node.tag.split('}')[-1] for node in two], ['p','figure'])
                for image, row, name in ((one[1], opening, '001'), (two[1], inline, '002')):
                    img = image.find('{*}img')
                    self.assertEqual(img.get('src'), 'images/figure-' + name + '.png')
                    self.assertEqual(img.get('width'), '216')
                    self.assertEqual(img.get('alt'), row['alt'])
                    self.assertEqual(image.find('{*}figcaption').text, row['caption'])
            inspect()
            for bad, kw in ((selection(inline, {**opening, 'chapter_title':'Stale'}), {}),
                            (images, {'vertical':True}),
                            (images, {'page_ornament':'segment'}),
                            (images, {'scholarly_note':ScholarlyNote(1, second_body, '1', 'Note.')})):
                self.assertFalse(run(bad, **kw).success)
                self.assertEqual(artifact.read_bytes(), frozen)
            self.assertTrue(run(selection(opening, inline)).success)
            inspect()
            book = BookSplit('Fixture',[Chapter(0, opening['chapter_title'], 'First chapter body.'),
                                         Chapter(1, 'Second', second_body)])
            withheld = d / 'missing' / 'new.epub'
            plan = SimpleNamespace(files=[('IMAGES/../images/figure-002.png', b'a')], licenses=[])
            with self.assertRaisesRegex(ValueError, 'conflicts'):
                build_epub(book, str(withheld), inline_figure=images, font_plan=plan)
            self.assertFalse(withheld.parent.exists())
