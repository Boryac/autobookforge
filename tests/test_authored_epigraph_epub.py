import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_epigraph import load_authored_epigraph
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AuthoredEpigraphTest(unittest.TestCase):
    def test_real_book_scope_order_and_stale_rejection(self):
        guide = Path('docs/AUTHORED-EPIGRAPH.md').read_text(encoding='utf-8')
        text = guide.split('```text\n')[1].split('\n```')[0]
        manifest_text = guide.split('```json\n')[1].split('\n```')[0]
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            source, manifest = root / 'book.txt', root / 'epigraph.json'
            manifest.write_text(manifest_text, encoding='utf-8')
            source.write_text(text, encoding='utf-8')
            data = json.loads(manifest_text)
            pipe = AutoBookPipeline(cache_dir=str(root / 'cache'))
            def run(**options):
                return pipe.run(str(source), PipelineOptions(
                    output_dir=str(root / 'book'), authored_epigraph=load_authored_epigraph(manifest),
                    cover=False, llm=False, correct_level=0, font_embed='none', use_cache=False, **options))
            result = run()
            self.assertTrue(result.success, result.message)
            path = Path(result.output_files['epub'])
            initial = path.read_bytes()
            with ZipFile(path) as z:
                chapter = ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
                css = z.read('EPUB/style/main.css')
            body = chapter.find(".//{*}div[@class='chapter-body']")
            fig = body.find("{*}figure[@class='chapter-epigraph']")
            self.assertEqual([fig.find('.//{*}blockquote/{*}p').text, fig.find('{*}figcaption').text],
                             [data['quote'], data['attribution']])
            self.assertTrue(list(body).index(fig) < len(body) - 1)
            self.assertEqual(body[-1].tag.split('}')[-1], 'p')
            self.assertIn(b'.chapter-epigraph', css)
            self.assertFalse(run(vertical=True).success)
            for stale in (text.replace(data['quote'], 'Different line.'), text + '\n\n' +
                          data['quote'] + '\n\n' + data['attribution']):
                source.write_text(stale, encoding='utf-8')
                self.assertFalse(run().success)
                self.assertEqual(path.read_bytes(), initial)

    def test_invalid_local_manifest_is_rejected(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / 'epigraph.json'
            path.write_text('{"chapter_index":0,"chapter_index":1,"quote":"x","attribution":"y"}', encoding='utf-8')
            with self.assertRaises(ValueError):
                load_authored_epigraph(path)
