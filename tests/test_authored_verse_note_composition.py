import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_verse import AuthoredVerse
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.scholarly_note import ScholarlyNote
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class VerseNoteCompositionTest(unittest.TestCase):
    def test_same_chapter_pipeline_and_consumed_line_collision(self):
        stanza = ('河灯都已落处。', '纸上仍有远方。')
        prose = '这些都是虚构信件。'
        # Build a fresh single-chapter fixture so normalization is not inferred.
        source_text = '\n\n'.join((stanza[0], stanza[1], prose)) + '\n'
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            path = root / 'source.txt'
            path.write_text(source_text, encoding='utf-8')
            pipe = AutoBookPipeline(cache_dir=str(root / 'cache'))
            verse = AuthoredVerse(0, (stanza,))
            def run(anchor):
                return pipe.run(str(path), PipelineOptions(
                    output_dir=str(root / 'out'), title='Verse test', cover=False, llm=False, correct_level=0,
                    font_embed='none', use_cache=False, authored_verse=verse,
                    scholarly_note=ScholarlyNote(0, anchor, '〔一〕', '原稿第七条。')))
            result = run(prose)
            self.assertTrue(result.success, result.message)
            artifact = Path(result.output_files['epub'])
            frozen = artifact.read_bytes()
            with ZipFile(artifact) as z:
                chapter = ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
            container = chapter.find(".//{*}div[@class='chapter-body']")
            group = container.find("{*}div[@class='authored-verse']")
            self.assertEqual([e.text for e in group.findall('.//{*}span')], list(stanza))
            self.assertIsNotNone(group.find('.//{*}br'))
            ref = container.find(".//{*}a[@id='abf-note-ref-001']")
            note = container.find("{*}aside[@id='abf-note-001']")
            self.assertEqual(ref.get('href'), '#' + note.get('id'))
            self.assertEqual(note.find('.//{*}a').get('href'), '#' + ref.get('id'))
            self.assertIs(container[-1], note)
            for consumed in stanza:
                outcome = run(consumed)
                self.assertFalse(outcome.success)
                self.assertIn('same manuscript row', outcome.message)
                self.assertEqual(artifact.read_bytes(), frozen)

    def test_different_chapters_keep_independent_renderers(self):
        rows = ('One line in the poem.', 'Another line in the poem.')
        book = BookSplit('Fixture', [Chapter(0, 'Verse', '\n'.join(rows)),
                                     Chapter(1, 'Reading notes', 'A sentence to annotate.')])
        with TemporaryDirectory() as scratch:
            epub = Path(scratch) / 'composed.epub'
            build_epub(book, str(epub), authored_verse=AuthoredVerse(0, (rows,)),
                       scholarly_note=ScholarlyNote(1, 'A sentence to annotate.', '1', 'Authored note.'))
            with ZipFile(epub) as z:
                verse = z.read('EPUB/chap_0000.xhtml')
                note = z.read('EPUB/chap_0001.xhtml')
            self.assertIn(b'authored-verse', verse)
            self.assertNotIn(b'abf-note-', verse)
            self.assertIn(b'abf-note-ref-001', note)
            self.assertNotIn(b'authored-verse', note)
