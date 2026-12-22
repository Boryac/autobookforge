from dataclasses import replace
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_system_panel import load_authored_system_panel
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AuthoredSystemPanelTest(unittest.TestCase):
    def test_native_panel_preserves_exact_source_and_ordinary_lookalike(self):
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            source=d/'field.txt'
            path=d/'panel.json'
            title='【系统】观察记录'
            lines=['状态：照明已恢复。','信标：东门 & 北窗。','下一条记录由作者填写。']
            chapter_title='第一章 明灯'
            payload=dict(chapter_index=0,chapter_title=chapter_title,title=title,rows=lines)
            ordinary='她说：“【系统】不是这段普通对话的标记。”'
            after='他合上记录册，转身走到窗边。'
            other='这章只有普通叙述，不生成提示框。'
            manuscript='\n\n'.join([chapter_title,ordinary,title,*lines,after,'第二章 屋外',other])
            def load(data):
                path.write_text(json.dumps(data,ensure_ascii=False),encoding='utf-8')
                return load_authored_system_panel(path)
            chosen=load(payload)
            source.write_text(manuscript,encoding='utf-8')
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(spec=chosen, output='out', **kw):
                return pipe.run(str(source),PipelineOptions(output_dir=str(d/output),cover=False,
                    correct_level=0,font_embed='none',use_cache=False,authored_system_panel=spec,**kw))
            with patch.object(pipe,'_setup_runner',side_effect=AssertionError('system panel route must be offline')):
                result=run()
                self.assertTrue(result.success,result.message)
                self.assertFalse(run(llm=True).success)
            self.assertTrue(result.epub_check['ok'])
            self.assertEqual(source.read_text(encoding='utf-8'),manuscript)
            path_epub=Path(result.output_files['epub'])
            prior=path_epub.read_bytes()
            with ZipFile(path_epub) as z:
                css=z.read('EPUB/style/main.css')
                self.assertIn(b'.abf-system-panel',css)
                self.assertNotIn(b'animation',css[css.index(b'.abf-system-panel'):])
                ch=ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
                self.assertEqual(ch.findtext('.//{*}h1'),chapter_title)
                prose=ch.find(".//*[@class='chapter-body']")
                before,panel,end=list(prose)
                self.assertEqual(before.text,ordinary)
                self.assertEqual(end.text,after)
                self.assertEqual(panel.get('class'),'abf-system-panel')
                heading=panel.find('{*}h2')
                self.assertEqual(heading.text,title)
                self.assertEqual(panel.get('aria-labelledby'),heading.get('id'))
                self.assertEqual([p.text for p in panel.findall('{*}div/{*}p')],lines)
                second=z.read('EPUB/chap_0001.xhtml')
                self.assertIn(other.encode(),second)
                self.assertNotIn(b'abf-system-panel',second)
            for invalid in ({'rows':[]},{'rows':['x']*9},{'chapter_index':True},{'rows':['跨\n行']},
                            {'chapter_title':'前导空白 '},{'assign': 'unknown'}):
                with self.assertRaises(ValueError):
                    load({**payload,**invalid})
            for case in (replace(chosen,chapter_title='第一章 已改名'),replace(chosen,chapter_index=2),
                         replace(chosen,rows=('状态已变更。',*chosen.rows[1:]))):
                self.assertFalse(run(case).success)
                self.assertFalse(run(case,'blocked').success)
                self.assertFalse((d/'blocked').exists())
            self.assertFalse(run(vertical=True).success)
            self.assertFalse(run(page_ornament='segment').success)
            source.write_text(manuscript+'\n\n'+'\n'.join([title,*lines]),encoding='utf-8')
            self.assertFalse(run().success)
            self.assertEqual(path_epub.read_bytes(),prior)
            source.write_text(manuscript,encoding='utf-8')
            legacy=run(None,'legacy')
            self.assertTrue(legacy.success,legacy.message)
            with ZipFile(legacy.output_files['epub']) as z:
                legacy_body=z.read('EPUB/chap_0000.xhtml')
                self.assertIn(title.encode(),legacy_body)
                self.assertNotIn(b'abf-system-panel',legacy_body)
