from dataclasses import replace
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_chat import load_authored_chat
from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from test_inline_epub_figure import png


def fixture(root: Path):
    guide = Path('docs/AUTHORED-CHAT-BUBBLES.md').read_text(encoding='utf-8')
    fence = chr(96) * 3
    def sample(kind):
        return guide.split(fence+kind+'\n',1)[1].split('\n'+fence,1)[0]
    source = root / 'lantern.txt'
    second = '第二章 渡口'
    third = '第三章 信封'
    plain = '她把信封收进了抽屉。'
    source.write_text(sample('text')+'\n\n'+second+'\n\n渡口边停着一艘小船。\n\n'
                      +third+'\n\n'+plain, encoding='utf-8')
    path = root / 'chat.json'
    path.write_text(sample('json'), encoding='utf-8')
    chat = load_authored_chat(path)
    rows = []
    blobs = (png((440, 230)), png((380, 224)))
    for index, (chapter_title, alt, caption, blob) in enumerate(zip(
        (sample('text').splitlines()[2], second), ('A lantern by the stair', 'A boat at the ferry'),
        ('Chapter one: the stair.', 'Chapter two: the ferry.'), blobs
    )):
        name = f'asset-{index}.png'
        (root / name).write_bytes(blob)
        rows.append(dict(chapter_index=index, chapter_title=chapter_title, placement="chapter_opener", png=name,
                         sha256=sha256(blob).hexdigest(), alt=alt, caption=caption))
    def selection(*records):
        manifest = root / 'figures.json'
        value = records[0] if len(records) == 1 else dict(schema='autobookforge.chapter-figures.v1', figures=records)
        manifest.write_text(json.dumps(value, ensure_ascii=False), encoding='utf-8')
        return load_inline_figure(manifest)
    return source, chat, rows, blobs, selection


class ChatOpenerCompositionTest(unittest.TestCase):
    def test_real_book_opener_then_prose_then_chat_then_prose_and_false_composition_holds(self):
        with TemporaryDirectory() as temp:
            root = Path(temp)
            source, chat, rows, blobs, choose = fixture(root)
            pipe = AutoBookPipeline(cache_dir=str(root/'cache'))
            def run(figures, chat_selection=chat, output='out', **opts):
                return pipe.run(str(source), PipelineOptions(output_dir=str(root/output), cover=False,
                    correct_level=0, font_embed='none', use_cache=False, authored_chat=chat_selection,
                    inline_figure=figures, **opts))
            selected = choose(*reversed(rows))
            result = run(selected)
            self.assertTrue(result.success, result.message)
            self.assertTrue(result.epub_check['ok'])
            artifact = Path(result.output_files['epub'])
            prior = artifact.read_bytes()
            with ZipFile(artifact) as archive:
                archive_members = archive.namelist()
                for index, (row, blob) in enumerate(zip(rows, blobs)):
                    chapter = ET.fromstring(archive.read(f'EPUB/chap_{index:04d}.xhtml'))
                    heading, figure, body = chapter.find('.//{*}body/{*}div')
                    self.assertEqual(heading.text, row['chapter_title'])
                    img = figure.find('{*}img')
                    self.assertEqual(img.get('alt'), row['alt'])
                    self.assertEqual(figure.find('{*}figcaption').text, row['caption'])
                    self.assertEqual(archive.read('EPUB/'+img.get('src')), blob)
                    if index == 0:
                        before, isolate, after = body
                        self.assertIn('收好的雨伞', before.text)
                        self.assertIn('桥口很滑', after.text)
                        self.assertEqual(isolate.get('role'), 'list')
                        self.assertEqual([(node.find('.//{*}strong').text,
                                           node.find(".//{*}p[@class='abf-chat-message']").text) for node in isolate],
                                         [(turn.speaker, turn.message) for turn in chat.turns])
                    else:
                        self.assertIsNone(body.find(".//*[@class='abf-chat']"))
                plain = archive.read('EPUB/chap_0002.xhtml')
                self.assertIn('她把信封收进了抽屉。'.encode(), plain)
                self.assertNotIn(b'<figure', plain)
                self.assertNotIn(b'abf-chat', plain)
                self.assertEqual(len(archive_members), len(set(archive_members)))
            single = run(choose(rows[0]), output='single')
            self.assertTrue(single.success, single.message)
            row = rows[1].copy()
            row.pop('chapter_title')
            row.pop('placement')
            row['after_paragraph'] = '渡口边停着一艘小船。'
            mixed = choose(rows[0], row)
            for selection, chosen_chat, options in (
                (mixed, chat, {}), (choose(row), chat, {}),
                (choose(rows[0], {**rows[1], 'chapter_title':'过期'}), chat, {}),
                (selected, replace(chat, chapter_index=2), {}),
                (selected, chat, {'vertical':True}),
                (selected, chat, {'page_ornament':'segment'}),
                (selected, chat, {'llm':True}),
            ):
                self.assertFalse(run(selection, chosen_chat, **options).success)
                self.assertEqual(artifact.read_bytes(), prior)
            self.assertTrue(run(mixed, None, output='previous-inline-mode').success)
            book = BookSplit('Fixture', [Chapter(0, rows[0]['chapter_title'], '正文。'),
                                         Chapter(1, rows[1]['chapter_title'], row['after_paragraph'])])
            with self.assertRaisesRegex(ValueError, 'chapter openers'):
                build_epub(book, str(root/'new'/'invalid.epub'), authored_chat=chat, inline_figure=mixed)
            self.assertFalse((root/'new').exists())
