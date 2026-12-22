from dataclasses import replace
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import build_epub
from autobookforge.core.reviewed_cover import ReviewedCover
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline import orchestrator
from test_inline_epub_figure import png


class ReviewedCoverPipelineTest(unittest.TestCase):
    def test_exact_reviewed_cover_without_generator_and_invalid_request_does_not_write(self):
        blob = png((400, 600))
        cover = ReviewedCover(blob, sha256(blob).hexdigest())
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source = root/'source.txt'
            source.write_text('第一章 雨天\n\n雨停了，我把书放回木架。', encoding='utf-8')
            pipe = orchestrator.AutoBookPipeline(cache_dir=str(root/'cache'))
            opts = orchestrator.PipelineOptions(output_dir=str(root/'out'), title='Rain Notes',
                reviewed_cover=cover, cover=True, correct_level=0, font_embed='none', use_cache=False)
            pipe.runner = object()  # A cached runner must not be used for this route.
            guard = AssertionError('Reviewed cover must not call generator or set up LLM')
            with patch.object(pipe,'_setup_runner',side_effect=guard), \
                    patch.object(orchestrator,'generate_cover',side_effect=guard), \
                    patch.object(orchestrator,'render_design_cover',side_effect=guard):
                result = pipe.run(str(source),opts)
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
                self.assertEqual(result.cover_path,'')
                artifact = Path(result.output_files['epub'])
                frozen = artifact.read_bytes()
                with ZipFile(artifact) as z:
                    package = ET.fromstring(z.read('EPUB/content.opf'))
                    img, = [i for i in package.findall('.//{*}manifest/{*}item')
                            if 'cover-image' in i.get('properties','').split()]
                    self.assertEqual((img.get('href'),img.get('media-type')),('cover.png','image/png'))
                    self.assertEqual(z.read('EPUB/cover.png'),blob)
                    meta = package.find(".//{*}meta[@name='cover']")
                    self.assertEqual(meta.get('content'),img.get('id'))
                    first = package.find('{*}spine')[0].get('idref')
                    link = package.find(f".//{{*}}item[@id='{first}']").get('href')
                    self.assertEqual(ET.fromstring(z.read('EPUB/'+link)).find('.//{*}img').get('src'),'cover.png')
                self.assertEqual(list(artifact.parent.glob('*.png')),[])
                for changes in ({'cover':False}, {'llm':True}, {'dry_run':True},
                                {'formats':['epub','pdf']}, {'reviewed_cover':blob}):
                    invalid = pipe.run(str(source),replace(opts,**changes))
                    self.assertFalse(invalid.success)
                    self.assertEqual(artifact.read_bytes(),frozen)
                with self.assertRaises(ValueError):
                    ReviewedCover(blob,'0'*64)
                with self.assertRaises(ValueError):
                    ReviewedCover(blob[:50],sha256(blob[:50]).hexdigest())

            book = BookSplit('Rain Notes',[Chapter(0,'雨天','雨停了。')])
            with self.assertRaisesRegex(ValueError,'cannot be combined'):
                build_epub(book,str(artifact),reviewed_cover=cover,cover_path=str(root/'missing.png'))
            with self.assertRaisesRegex(ValueError,'conflicts'):
                build_epub(book,str(artifact),reviewed_cover=cover,
                    font_plan=SimpleNamespace(files=[('example/../COVER.PNG',b'font')],licenses=[]))
            self.assertEqual(artifact.read_bytes(),frozen)
