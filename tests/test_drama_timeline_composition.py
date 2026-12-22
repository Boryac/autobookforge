from dataclasses import replace
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_timeline import load_authored_timeline
from autobookforge.core.dramatic_script_manifest import load_dramatic_script
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.scholarly_note import ScholarlyNote
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


def mixed_fixture(directory):
    fence=chr(96)*3
    def snippet(file,k):
        guide=(Path('docs')/file).read_text(encoding='utf-8')
        return guide.split(fence+k+'\n',1)[1].split('\n'+fence,1)[0]
    drama_file='AUTHORED-DRAMATIC-SCRIPT.md'
    timeline_file='AUTHORED-TIMELINE.md'
    script=snippet(drama_file,'text')
    timeline=snippet(timeline_file,'text').split('第一章 观察记录',1)[1]
    source=directory/'mixed.txt'
    source.write_text(script+'\n\n第二章 观察记录'+timeline,encoding='utf-8')
    first=directory/'script.json'
    first.write_text(snippet(drama_file,'json'),encoding='utf-8')
    second=directory/'timeline.json'
    data=json.loads(snippet(timeline_file,'json'))
    data['chapter_index']=1
    second.write_text(json.dumps(data),encoding='utf-8')
    return source,load_dramatic_script(first),load_authored_timeline(second)


class DramaTimelineCompositionTest(unittest.TestCase):
    def test_distinct_chapters_and_exact_pair_only(self):
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            src,drama,timeline=mixed_fixture(d)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(s=drama,t=timeline,**opts):
                return pipe.run(str(src),PipelineOptions(output_dir=str(d/'out'),cover=False,llm=False,
                    correct_level=0,font_embed='none',use_cache=False,dramatic_script=s,authored_timeline=t,**opts))

            result=run()
            self.assertTrue(result.success,result.message)
            self.assertTrue(result.epub_check['ok'])
            artifact=Path(result.output_files['epub'])
            original=artifact.read_bytes()
            with ZipFile(artifact) as z:
                chapter0=ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
                chapter1=ET.fromstring(z.read('EPUB/chap_0001.xhtml'))
            section0=chapter0.find(".//{*}div[@class='dramatic-script']")
            section1=chapter1.find(".//{*}section[@class='abf-timeline']")
            self.assertEqual([e.get('class') for e in section0],['script-turn','script-stage','script-turn'])
            self.assertEqual([(e.find('.//{*}span').text,e.find('.//{*}p').text) for e in section1.findall('.//{*}li')],
                             [(e.date_label,e.event) for e in timeline.events])
            self.assertIsNone(chapter0.find(".//{*}section[@class='abf-timeline']"))
            self.assertIsNone(chapter1.find(".//{*}div[@class='dramatic-script']"))
            self.assertTrue(any(p.text and p.text.startswith('“找票吗？') for p in chapter0.findall('.//{*}p')))
            same=run(t=replace(timeline,chapter_index=0))
            self.assertFalse(same.success)
            self.assertIn('不同',same.message)
            self.assertFalse(run(t=replace(timeline,title='Changed title')).success)
            self.assertFalse(run(s=replace(drama,chapter_index=1)).success)
            self.assertFalse(run(vertical=True).success)
            self.assertFalse(run(scholarly_note=ScholarlyNote(0,'Unrelated.','1','No third layout.')).success)
            self.assertEqual(artifact.read_bytes(),original)
            missing=d/'missing'/'no.epub'
            with self.assertRaisesRegex(ValueError,'different chapters'):
                build_epub(BookSplit('Fixture',[Chapter(0,'Chapter','Body.')]),str(missing),
                           dramatic_script=drama,authored_timeline=replace(timeline,chapter_index=0))
            self.assertFalse(missing.parent.exists())
