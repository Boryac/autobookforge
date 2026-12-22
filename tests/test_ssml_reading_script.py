from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.ssml_reading_script import build_ssml_reading_script

NS = {'s': 'http://www.w3.org/2001/10/synthesis'}
XML_LANG = '{http://www.w3.org/XML/1998/namespace}lang'


class SsmlReadingScriptTest(unittest.TestCase):
    def test_guide_two_chapters_exact_voices_xml_and_deterministic_receipt(self):
        guide=Path('docs/SSML-READING-SCRIPT.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def snippet(k):
            return guide.split(fence+k+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as folder:
            d=Path(folder)
            src,manifest=d/'reading.txt',d/'voices.json'
            src.write_text(snippet('text'),encoding='utf-8')
            manifest.write_text(snippet('json'),encoding='utf-8')
            data=json.loads(snippet('json'))
            output=build_ssml_reading_script(src,manifest,d/'reading.zip')
            same=build_ssml_reading_script(src,manifest,d/'same.zip')
            exact=output.read_bytes()
            self.assertEqual(same.read_bytes(),exact)
            with ZipFile(output) as z:
                self.assertEqual(z.namelist(),['chapter-001-001.ssml','chapter-002-001.ssml','manifest.json'])
                receipt=json.loads(z.read('manifest.json'))
                self.assertEqual(receipt['source_sha256'],sha256(src.read_bytes()).hexdigest())
                self.assertEqual(receipt['plan_sha256'],sha256(manifest.read_bytes()).hexdigest())
                for k,chapter in enumerate(receipt['chapters']):
                    self.assertEqual(chapter['title'],data['chapters'][k]['title'])
                    chunk=chapter['chunks'][0]
                    xml=z.read(chunk['file'])
                    self.assertEqual(sha256(xml).hexdigest(),chunk['sha256'])
                    ssml=ET.fromstring(xml)
                    self.assertEqual(ssml.tag,'{'+NS['s']+'}speak')
                    self.assertEqual(ssml.get(XML_LANG),'zh-CN')
                    self.assertEqual(ssml.get('version'),'1.1')
                    p=ssml.findall('s:p',NS)
                    for i,(row,passage) in enumerate(zip(p,data['chapters'][k]['passages'],strict=True),1):
                        role=data['roles'][passage['role']]
                        self.assertEqual(chunk['passages'][i-1],{'ordinal':i,'role':passage['role']})
                        voice=row.find('s:voice',NS)
                        self.assertEqual(voice.get('name'),role['voice'])
                        lang=voice.find('s:lang',NS)
                        self.assertEqual(lang.get(XML_LANG),role['language'])
                        self.assertEqual(lang.text,passage['text'])
                        self.assertEqual(len(lang),0)
                    if k==0:
                        self.assertIn(b'&lt;A&gt; &amp; &lt;B&gt;',xml)
            with self.assertRaises(FileExistsError):
                build_ssml_reading_script(src,manifest,output)
            self.assertEqual(output.read_bytes(),exact)
            src.write_text(snippet('text')+'\nMissing from manifest.',encoding='utf-8')
            invalid=d/'invalid.zip'
            with self.assertRaisesRegex(ValueError,'exact ordered'):
                build_ssml_reading_script(src,manifest,invalid)
            self.assertFalse(invalid.exists())
            src.write_text(snippet('text'),encoding='utf-8')
            data['roles']['guest']['voice']='invalid/remote?'
            manifest.write_text(json.dumps(data),encoding='utf-8')
            with self.assertRaisesRegex(ValueError,'voice label'):
                build_ssml_reading_script(src,manifest,invalid)
            self.assertFalse(invalid.exists())

    def test_bounded_chunks_keep_full_text_and_step_ordinals(self):
        with TemporaryDirectory() as folder:
            d=Path(folder)
            src,plan=d/'book.txt',d/'plan.json'
            paragraphs=[str(i)+('Q'*1040) for i in range(1,6)]
            src.write_text('First\n'+'\n'.join(paragraphs),encoding='utf-8')
            data=dict(language='en',roles={'narrator':{'voice':'LocalLabel','language':'en-US'}},
                      chapters=[{'title':'First','passages':[dict(role='narrator',text=t) for t in paragraphs]}])
            plan.write_text(json.dumps(data),encoding='utf-8')
            archive=build_ssml_reading_script(src,plan,d/'chunks.zip')
            with ZipFile(archive) as z:
                record=json.loads(z.read('manifest.json'))
                chunks=record['chapters'][0]['chunks']
                self.assertEqual([[p['ordinal'] for p in c['passages']] for c in chunks],[[1,2],[3,4],[5]])
                recovered=[]
                for chunk in chunks:
                    root=ET.fromstring(z.read(chunk['file']))
                    recovered.extend(e.text for e in root.findall('.//s:lang',NS))
                self.assertEqual(recovered,paragraphs)
            plan.write_text('{"chapters":[],"chapters":[]}',encoding='utf-8')
            with self.assertRaisesRegex(ValueError,'Duplicate'):
                build_ssml_reading_script(src,plan,d/'duplicate.zip')
