from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_verse import AuthoredVerse
from autobookforge.core.scholarly_note import ScholarlyNote
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class VerticalEpubProgressionTest(unittest.TestCase):
    def test_vertical_sets_spine_hint_not_xhtml_language_or_literal_order(self):
        with TemporaryDirectory() as temp:
            root=Path(temp)
            p=root/'source.txt'
            verse=AuthoredVerse(0,(('雨打窗纱三两声。','门外旧灯明。'),('旧册编号 ABF 27。','页边写着 1923 年。')))
            note=ScholarlyNote(0,'她把甲本取出来核对。','笺一','旧册的 27 号不是这里的版次。')
            first=['第一章 旧册',note.paragraph,*[line for stanza in verse.stanzas for line in stanza],
                   '她照着旧书的日期登记，没有添写空缺处。']
            last=['第二章 归档','正文只保留原来的字号编号和内容，不改变条目的先后顺序。']
            p.write_text('\n\n'.join([*first,*last]),encoding='utf-8')
            pipe=AutoBookPipeline(cache_dir=str(root/'cache'))
            def run(vertical):
                return pipe.run(str(p),PipelineOptions(output_dir=str(root/str(vertical)),cover=False,correct_level=0,
                    font_embed='none',use_cache=False,style='guoxue',page_ornament='none',vertical=vertical,
                    authored_verse=verse,scholarly_note=note))
            horizontal, vertical=run(False),run(True)
            for result in (horizontal,vertical):
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
            effects=[]
            for i,result in enumerate((horizontal,vertical)):
                with ZipFile(result.output_files['epub']) as z:
                    opf=ET.fromstring(z.read('EPUB/content.opf'))
                    spine=opf.find('{*}spine')
                    self.assertEqual(spine.get('page-progression-direction'),'rtl' if i else None)
                    self.assertIsNone(opf.get('dir'))
                    order=[el.get('idref') for el in spine]
                    nav=z.read('EPUB/nav.xhtml')
                    typography=z.read('EPUB/style/typography.css')
                    self.assertEqual(b'writing-mode: vertical-rl' in typography,bool(i))
                    chapter=ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
                    self.assertEqual(chapter.get('{http://www.w3.org/XML/1998/namespace}lang'),'zh-Hans')
                    self.assertIsNone(chapter.get('dir'))
                    native_body=chapter.find('{*}body')
                    self.assertIsNone(native_body.get('dir'))
                    wrapper=native_body.find('{*}div')
                    self.assertEqual('abf-vertical' in wrapper.get('class').split(),bool(i))
                    body=wrapper.find('./*[@class="chapter-body"]')
                    linked,stanza,prose,aside=list(body)
                    self.assertEqual([p.tag.rsplit('}',1)[-1] for p in stanza[1]],['span','br','span'])
                    self.assertEqual([p.text for p in stanza.findall('.//{*}span')],[line for s in verse.stanzas for line in s])
                    self.assertEqual(prose.text,first[-1])
                    self.assertEqual(linked.find('.//{*}a').get('href'),'#'+aside.get('id'))
                    self.assertEqual(aside.find('.//{*}a').get('href'),'#'+linked.find('.//{*}a').get('id'))
                    self.assertIn(note.note,''.join(aside.itertext()))
                    effects.append((order,nav,ET.tostring(body)))
            self.assertEqual(effects[0],effects[1])
