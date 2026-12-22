import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_composition import load_authored_composition
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class CompositionVerseEpigraphTest(unittest.TestCase):
    def test_stanzas_opening_attribution_and_prior_letter_in_separate_chapters(self):
        with TemporaryDirectory() as temp:
            d=Path(temp)
            source=d/'book.txt'
            plan=d/'composition.json'
            titles=['第一章 雨夜','第二章 岸边','第三章 来信']
            stanzas=[['空桥横过北山脚。','听见冷雨打窗棂。'],['晨星照见旧船桨。','白纸折成新风帆。']]
            quote,attribution='我们在雾里看见还亮着的灯。','——《渡口记》，小岑'
            letter=dict(chapter_index=2,date='五月十五日',salutation='审稿人您好：',
                paragraphs=['我把访问记录整理完了。'],signoff='小岑 敬上')
            rows=(
                (titles[0],'旅人走到了木桥上。',*stanzas[0],*stanzas[1],'他把最后一行念完了。'),
                (titles[1],quote,attribution,'这句旧话写在木匾上，路人纷纷驻足。'),
                (titles[2],'这是访谈结束后收到的来信。',letter['date'],letter['salutation'],
                 *letter['paragraphs'],letter['signoff'],'我们把信封存档。')
            )
            def write(chapters):
                text='\n\n'.join(line for chapter in chapters for line in chapter)
                source.write_text(text,encoding='utf-8')
            write(rows)
            picks=[]
            for i,(kind,data) in enumerate((
                ('verse',dict(chapter_index=0,stanzas=stanzas)),
                ('epigraph',dict(chapter_index=1,quote=quote,attribution=attribution)),
                ('letter',letter),
            )):
                name=kind+'.json'
                (d/name).write_text(json.dumps(data,ensure_ascii=False),encoding='utf-8')
                picks.append(dict(kind=kind,chapter_title=titles[i],selection=name))
            plan.write_text(json.dumps(dict(schema='autobookforge.authored-composition.v1',placements=picks[::-1]),
                                       ensure_ascii=False),encoding='utf-8')
            selection=load_authored_composition(plan)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(target='out'):
                return pipe.run(str(source),PipelineOptions(output_dir=str(d/target),cover=False,correct_level=0,
                    font_embed='none',use_cache=False,authored_composition=selection,style='versefolio'))
            result=run()
            self.assertTrue(result.success,result.message)
            self.assertTrue(result.epub_check['ok'])
            path=Path(result.output_files['epub'])
            frozen=path.read_bytes()
            with ZipFile(path) as z:
                css=z.read('EPUB/style/main.css')
                self.assertIn(b'.authored-verse .verse-line',css)
                self.assertIn(b'.chapter-epigraph > figcaption',css)
                for i in range(3):
                    chapter=ET.fromstring(z.read(f'EPUB/chap_{i:04d}.xhtml'))
                    self.assertEqual(chapter.find('.//{*}h1').text,titles[i])
                    body=chapter.find(".//*[@class='chapter-body']")
                    ids=[node.get('id') for node in chapter.iter() if 'id' in node.attrib]
                    self.assertEqual(len(ids),len(set(ids)))
                    if i==0:
                        self.assertEqual(body[0].text,rows[i][1])
                        self.assertEqual(body[2].text,rows[i][-1])
                        verse=body.find("./*[@class='authored-verse']")
                        self.assertEqual(len(verse),2)
                        for lines,stanza in zip(stanzas,verse):
                            self.assertEqual([el.tag.rsplit('}',1)[-1] for el in stanza],['span','br','span'])
                            self.assertEqual([el.text for el in stanza.findall('{*}span')],lines)
                    elif i==1:
                        self.assertEqual(body[0].get('class'),'chapter-epigraph')
                        self.assertEqual(body[0].find('{*}blockquote/{*}p').text,quote)
                        self.assertEqual(body[0].find('{*}figcaption').text,attribution)
                        self.assertEqual(body[1].text,rows[i][-1])
                    else:
                        self.assertIsNotNone(body.find("./*[@class='abf-letter']"))
            displaced=(titles[1],rows[1][-1],quote,attribution)
            for changed in ([rows[0],displaced,rows[2]],
                            [rows[0],(titles[1],quote,'不同的署名',rows[1][-1]),rows[2]],
                            [(titles[0],rows[0][1],*stanzas[0],stanzas[1][1],stanzas[1][0],rows[0][-1]),
                             rows[1],rows[2]],
                            [rows[0],rows[1],(*rows[2],quote,attribution)]):
                write(changed)
                self.assertFalse(run().success)
                self.assertFalse(run('not-made').success)
                self.assertFalse((d/'not-made').exists())
                self.assertEqual(path.read_bytes(),frozen)
