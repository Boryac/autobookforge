from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile
import wave

from autobookforge.core.ssml_reading_script import build_ssml_reading_script
from check_ssml_audio_delivery import verify_audio_delivery


class SsmlAudioDeliveryTest(unittest.TestCase):
    def test_real_wav_frames_and_author_ranges_without_copy_or_overwrite(self):
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            text=d/'source.txt'
            plan=d/'voices.json'
            parts=['Long segment '+str(i)+'Q'*1040 for i in range(1,4)]
            short='A short second note.'
            text.write_text('One\n'+'\n'.join(parts)+'\nTwo\n'+short,encoding='utf-8')
            plan.write_text(json.dumps(dict(language='en',roles={'a':{'voice':'Demo','language':'en'}},
                chapters=[{'title':'One','passages':[dict(role='a',text=p) for p in parts]},
                          {'title':'Two','passages':[dict(role='a',text=short)]}])),encoding='utf-8')
            script=build_ssml_reading_script(text,plan,d/'source.zip')
            first,second=d/'first.wav',d/'second.wav'
            for path,frames in ((first,2560),(second,1600)):
                with wave.open(str(path),'wb') as f:
                    f.setparams((1,2,8000,frames,'NONE','not compressed'))
                    f.writeframes(b'\0'*(2*frames))
            original_wav=(first.read_bytes(),second.read_bytes())
            original_ssml=script.read_bytes()
            wav_digest=[sha256(b).hexdigest() for b in original_wav]
            rows=[
                dict(chunk='chapter-002-001.ssml',wav=second.name,sha256=wav_digest[1]),
                dict(chunk='chapter-001-002.ssml',wav=first.name,sha256=wav_digest[0],start_ms=100,end_ms=320),
                dict(chunk='chapter-001-001.ssml',wav=first.name,sha256=wav_digest[0],start_ms=0,end_ms=90),
            ]
            data=dict(schema='autobookforge.ssml-audio-map.v1',ssml_sha256=sha256(original_ssml).hexdigest(),mappings=rows)
            author=d/'audio-map.json'
            def save():
                author.write_text(json.dumps(data),encoding='utf-8')
            save()
            result=d/'receipt.json'
            cli=Path(__file__).resolve().with_name('check_ssml_audio_delivery.py')
            completed=subprocess.run([sys.executable,'-B',str(cli),str(script),str(author),str(result)],
                                     capture_output=True,text=True)
            self.assertEqual(completed.returncode,0,completed.stderr)
            frozen=result.read_bytes()
            receipt=json.loads(frozen)
            self.assertEqual(receipt['audio_map_sha256'],sha256(author.read_bytes()).hexdigest())
            self.assertEqual(receipt['ssml_zip_sha256'],sha256(original_ssml).hexdigest())
            self.assertEqual((receipt['files'][first.name]['frames'],receipt['files'][first.name]['duration_ms_floor']),
                             (2560,320))
            self.assertEqual(receipt['files'][second.name]['duration_ms_floor'],200)
            self.assertEqual([(r['chapter'],r['chunk'],r['start_ms'],r['end_ms']) for r in receipt['mappings']],
                             [(1,1,0,90),(1,2,100,320),(2,1,None,None)])
            self.assertEqual(set(d.glob('*.wav')),{first,second})
            with self.assertRaises(FileExistsError):
                verify_audio_delivery(script,author,result)
            self.assertEqual(result.read_bytes(),frozen)
            missing=d/'must-not-exist.json'
            broken=dict(rows[1])
            def reject(reason):
                save()
                with self.assertRaisesRegex(ValueError,reason):
                    verify_audio_delivery(script,author,missing)
                self.assertFalse(missing.exists())
            rows[1]['end_ms']=321
            reject('duration')
            rows[1]['end_ms']=320; rows[1]['start_ms']=80
            reject('nonoverlapping')
            rows[1]=dict(broken)
            del rows[1]['start_ms']; del rows[1]['end_ms']
            reject('nonoverlapping')
            rows[1]=dict(broken)
            rows[1]['sha256']='0'*64
            reject('conflicting')
            rows[1]=dict(broken)
            rows[0]['sha256']='0'*64
            reject('digest')
            rows[0]['sha256']=wav_digest[1]
            withheld=rows.pop(0)
            reject('every')
            rows.insert(0,withheld)
            clipped=original_wav[1][:-20]
            broken_path=d/'truncated.wav'
            broken_path.write_bytes(clipped)
            rows[0]={**withheld,'wav':broken_path.name,'sha256':sha256(clipped).hexdigest()}
            reject('PCM frames')
            rows[0]=withheld
            altered=d/'altered.zip'
            with ZipFile(script) as previous,ZipFile(altered,'w') as z:
                for name in previous.namelist():
                    blob=previous.read(name)
                    z.writestr(name,blob+(b' ' if name=='chapter-001-002.ssml' else b''))
            data['ssml_sha256']=sha256(altered.read_bytes()).hexdigest()
            save()
            with self.assertRaisesRegex(ValueError,'differs from the authored receipt'):
                verify_audio_delivery(altered,author,missing)
            self.assertFalse(missing.exists())
            self.assertEqual((first.read_bytes(),second.read_bytes()),original_wav)
            self.assertEqual(script.read_bytes(),original_ssml)
