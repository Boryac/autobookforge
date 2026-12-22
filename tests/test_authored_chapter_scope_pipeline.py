from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_glossary import AuthoredGlossary, GlossaryEntry, GlossaryReference
from autobookforge.core.authored_timeline import AuthoredTimeline, TimelineEvent
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AuthoredChapterScopePipelineTest(unittest.TestCase):
    def test_numbered_scope_rejects_relocated_glossary_and_timeline_before_effects(self):
        paragraph = '他收好纸桥的图，随后去关窗。'
        events = (TimelineEvent('暮春', '他们来到桥边。'), TimelineEvent('初夏', '他们再次出发。'))
        filler = '风吹过小路，远处的屋顶还留着雨水。' * 12
        spans = [
            ('第一章 出发', filler),
            ('第二章 回家', filler),
            ('第三章 在桥边', '\n\n'.join([paragraph, '旅途纪事',
                *[line for event in events for line in (event.date_label,event.event)], filler])),
            ('第四章 天亮', filler),
        ]

        def manuscript(chapters):
            return '\n\n'.join(line for chapter in chapters for line in chapter)

        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            src=root/'book.txt'
            pipe=AutoBookPipeline(cache_dir=str(root/'cache'))
            def run(output, **options):
                return pipe.run(str(src),PipelineOptions(output_dir=str(root/output),cover=False,
                    correct_level=0,font_embed='none',use_cache=False,**options))
            for role in ('authored_glossary','authored_timeline'):
                def selection(index):
                    if role == 'authored_glossary':
                        return AuthoredGlossary((GlossaryEntry('纸桥','这里指纸做的桥的模型。',
                            (GlossaryReference(index,paragraph),)),))
                    return AuthoredTimeline(index,'旅途纪事',events)

                def assert_exact_chapter(result, index, title):
                    self.assertTrue(result.success,result.message)
                    self.assertTrue(result.epub_check['ok'])
                    path=Path(result.output_files['epub'])
                    with ZipFile(path) as z:
                        chapter=ET.fromstring(z.read(f'EPUB/chap_{index:04d}.xhtml'))
                    self.assertEqual(chapter.find('.//{*}h1').text,title)
                    self.assertIn(paragraph,''.join(chapter.itertext()))
                    if role == 'authored_glossary':
                        self.assertEqual(chapter.find(".//{*}a[@href='abf-glossary.xhtml#abf-glossary-term-1']").text,'纸桥')
                    else:
                        self.assertIsNotNone(chapter.find(".//*[@class='abf-timeline']"))
                    return path

                src.write_text(manuscript(spans),encoding='utf-8')
                accepted=assert_exact_chapter(run(role,**{role:selection(2)}),2,'第三章 在桥边')
                original=accepted.read_bytes()
                duplicate=[*spans[:2],('第二章 在桥边',spans[2][1]),('第三章 天亮',spans[3][1])]
                src.write_text(manuscript(duplicate),encoding='utf-8')
                with patch.object(pipe,'_setup_runner',side_effect=AssertionError('reject before runner/cleaning')):
                    refused=run(role,**{role:selection(1)})
                    self.assertFalse(refused.success)
                    self.assertIn('Ambiguous explicit chapter numbers on lines',refused.message)
                    self.assertFalse(run(role+'-absent',**{role:selection(1)}).success)
                self.assertFalse((root/(role+'-absent')).exists())
                self.assertEqual(accepted.read_bytes(),original)
                self.assertTrue(run(role+'-ordinary').success)

                volume_spans=[('第一卷 北岸',),*spans[:2],('第二卷 南岸',),
                              ('第一章 在桥边',spans[2][1]),('第二章 天亮',spans[3][1])]
                src.write_text(manuscript(volume_spans),encoding='utf-8')
                assert_exact_chapter(run(role+'-volumes',**{role:selection(2)}),2,'第一章 在桥边')


                src.write_text(filler + '\n\n' + spans[2][1],encoding='utf-8')
                unnumbered=run(role+'-unnumbered',**{role:selection(0)})
                self.assertTrue(unnumbered.success,unnumbered.message)
                self.assertTrue(unnumbered.epub_check['ok'])
