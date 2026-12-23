from dataclasses import replace
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_external_link import load_authored_external_link
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AuthoredExternalLinkEpubTest(unittest.TestCase):
    def test_real_package_keeps_only_exact_authored_url_and_never_fetches(self):
        g=Path('docs/AUTHORED-EXTERNAL-LINK.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(k):
            return g.split(fence+k+'\n',1)[1].split('\n'+fence,1)[0]
        text=sample('text')+'\n\nhttps://example.net/unselected'
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            src=d/'book.txt'
            src.write_text(text,encoding='utf-8')
            manifest=d/'link.json'
            manifest.write_text(sample('json'),encoding='utf-8')
            spec=load_authored_external_link(manifest)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(link=spec,output='out',**opts):
                return pipe.run(str(src),PipelineOptions(output_dir=str(d/output),cover=False,
                    correct_level=0,font_embed='none',use_cache=False,authored_external_link=link,**opts))
            with patch.object(pipe,'_setup_runner',side_effect=AssertionError('offline link must bypass LLM')), \
                    patch('socket.getaddrinfo',side_effect=AssertionError('no DNS lookup')), \
                    patch('socket.socket.connect',side_effect=AssertionError('no URL connection')):
                result=run()
                self.assertTrue(result.success,result.message)
                self.assertFalse(run(llm=True).success)
            self.assertTrue(result.epub_check['ok'])
            artifact=Path(result.output_files['epub'])
            frozen=artifact.read_bytes()
            with ZipFile(artifact) as z:
                payload=z.read('EPUB/chap_0000.xhtml')
                chapter=ET.fromstring(payload)
                self.assertFalse(any(item.endswith('.js') for item in z.namelist()))
            body=chapter.find(".//{*}div[@class='chapter-body']")
            links=body.findall('.//{*}a')
            self.assertEqual(len(links),1)
            self.assertEqual(links[0].get('href'),spec.url)
            self.assertEqual(links[0].text,spec.label)
            self.assertEqual(links[0].find('{*}span').text,spec.url)
            self.assertIn('https://example.net/unselected', ''.join(body.itertext()))
            self.assertNotIn('unselected', ''.join(links[0].itertext()))
            self.assertFalse(run(replace(spec,chapter_index=9)).success)
            self.assertFalse(run(replace(spec,url='https://example.org/stale')).success)
            src.write_text(text+'\n\n'+spec.label+'\n\n'+spec.url,encoding='utf-8')
            self.assertFalse(run().success)
            self.assertEqual(artifact.read_bytes(),frozen)
            src.write_text(text,encoding='utf-8')
            legacy=run(None,output='ordinary')
            self.assertTrue(legacy.success,legacy.message)
            with ZipFile(legacy.output_files['epub']) as z:
                plain=z.read('EPUB/chap_0000.xhtml')
                self.assertNotIn(b'abf-external-link',plain)
                self.assertIn(spec.url, ''.join(ET.fromstring(plain).itertext()))
                self.assertFalse(ET.fromstring(plain).findall(".//{*}a[@href='%s']" % spec.url))
