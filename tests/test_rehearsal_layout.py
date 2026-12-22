import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.dramatic_script import ScriptSpeech
from autobookforge.core.dramatic_script_manifest import load_dramatic_script
from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class RehearsalLayoutTest(unittest.TestCase):
    def test_exact_script_and_framing_prose_in_actual_style_only_rehearsal_archive(self):
        self.assertEqual(normalize_style('排演'),'rehearsal')
        self.assertIn({'id':'rehearsal','label':'排演（候选）','file':'rehearsal.css'},style_choices())
        docs=Path('docs/REHEARSAL-LAYOUT-CANDIDATE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(name):
            return docs.split(fence+name+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as temp:
            d=Path(temp)
            manuscript=d/'rehearsal.txt'
            payload=json.loads(sample('json'))
            cue=payload['roles'][1]['cue']
            long_cue='门灯旁正在复核手稿的角色提示'*6+'：'
            payload['roles'][1]['cue']=long_cue
            manuscript.write_text(sample('text').replace(cue,long_cue),encoding='utf-8')
            manifest=d/'script.json'
            manifest.write_text(json.dumps(payload,ensure_ascii=False),encoding='utf-8')
            script=load_dramatic_script(manifest)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(style):
                return pipe.run(str(manuscript),PipelineOptions(output_dir=str(d/style),style=style,cover=False,
                    correct_level=0,font_embed='none',use_cache=False,dramatic_script=script))
            rehearsal,standard=run('排演'),run('literary')
            for result in (rehearsal,standard):
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
            with ZipFile(rehearsal.output_files['epub']) as edited, ZipFile(standard.output_files['epub']) as base:
                self.assertEqual(edited.namelist(),base.namelist())
                for name in ('EPUB/chap_0000.xhtml','EPUB/chap_0001.xhtml','EPUB/nav.xhtml'):
                    self.assertEqual(edited.read(name),base.read(name))
                chapter=ET.fromstring(edited.read('EPUB/chap_0000.xhtml'))
                head=chapter.find('{*}head')
                for link in head.findall("{*}link[@rel='stylesheet']"):
                    head.remove(link)
                self.assertFalse(head.findall("{*}link[@rel='stylesheet']"))
                article=chapter.find(".//*[@class='abf-script']")
                self.assertEqual(article.findtext('{*}h1'),'第一章 第一幕候车室')
                lead,staging,after=list(article.find("./*[@class='chapter-body']"))
                self.assertEqual(lead.text,'这是导演在排练前写下的说明。')
                self.assertEqual(after.text,'“我也听见了。”这一句是原稿里的普通正文，不是剧本选段。')
                self.assertEqual(len(staging),len(script.roles))
                for node,role in zip(staging,script.roles):
                    if isinstance(role,ScriptSpeech):
                        self.assertEqual(node.get('class'),'script-turn')
                        self.assertEqual([p.get('class') for p in node],['script-cue','script-speech'])
                        self.assertEqual(node[0].findtext('{*}strong'),role.cue)
                        self.assertEqual(node[1].text,role.speech)
                    else:
                        self.assertEqual(node.get('class'),'script-stage')
                        self.assertEqual(node.text,role.text)
                second=ET.fromstring(edited.read('EPUB/chap_0001.xhtml'))
                self.assertIsNone(second.find(".//*[@class='dramatic-script']"))
                css=edited.read('EPUB/style/main.css')
                for marker in (b'--rehearsal-cue-width: clamp(7rem, 21%, 11rem)',b'max-width: 34em',
                               b'display: block',b'@media screen and (min-width: 48em)',
                               b'grid-template-columns: minmax(0, var(--rehearsal-cue-width)) minmax(0, 1fr)',
                               b'margin-inline-start: calc(var(--rehearsal-cue-width) + var(--rehearsal-gutter))'):
                    self.assertIn(marker,css)
                self.assertTrue(b'text-align: left;\n  text-align: start;' in css,'physical LTR fallback missing')
                self.assertNotIn(b'--rehearsal-cue-width',base.read('EPUB/style/main.css'))
