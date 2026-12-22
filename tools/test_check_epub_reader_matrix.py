from hashlib import sha256
import json
import os
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase

from check_epub_reader_matrix import verify_matrix
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class RecordedReaderMatrixTest(TestCase):
    def test_real_epub_explicit_evidence_pass_fail_missing_and_stale(self):
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            book=root/'book.epub'
            manifest=root/'matrix.json'
            evidence=root/'synthetic-note.txt'
            raw_evidence=b'Synthetic private test observation.'
            evidence.write_bytes(raw_evidence)
            build_epub(BookSplit('Private title',[Chapter(0,'Chapter','Source paragraph.')]),str(book))
            payload=book.read_bytes()
            digest=sha256(payload).hexdigest()
            row={'device':'Synthetic device','application':'Synthetic reader','version':'1.2.3','recorded_on':'2026-12-21',
                 'orientation':'portrait','theme':'light','large_text_percent':200,
                 'checks':{key:{'status':'pass','conditions':'Manually documented synthetic condition.',
                                'evidence':{'file':evidence.name,'sha256':sha256(raw_evidence).hexdigest()}}
                           for key in ('toc_navigation','annotation_return','large_text','reading_order')}}
            declaration={'schema':'autobookforge.epub-reader-observations.v1','epub_sha256':digest,
                         'epub_bytes':len(payload),'readers':[row]}
            def write():
                manifest.write_text(json.dumps(declaration),encoding='utf-8')
            write()
            passed=verify_matrix(book,manifest)
            self.assertEqual(passed['state'],'all_recorded_pass')
            env={k:v for k,v in os.environ.items() if k not in {'PYTHONPATH','PYTHONHOME'}}
            tool=Path(__file__).with_name('check_epub_reader_matrix.py').resolve()
            cli=subprocess.run([sys.executable,'-X','utf8','-B',str(tool),str(book),str(manifest)],
                               cwd=root,env=env,capture_output=True)
            self.assertEqual(cli.returncode,0,cli.stderr)
            self.assertEqual(json.loads(cli.stdout),passed)
            self.assertFalse(passed['independent_device_test'])
            self.assertFalse(passed['compatibility_certified'])
            self.assertNotIn('synthetic-note.txt',str(passed))
            self.assertNotIn('Private title',str(passed))
            row['checks']['reading_order']['status']='fail'
            row['large_text_percent']=125
            del row['checks']['annotation_return']
            write()
            held=verify_matrix(book,manifest)
            self.assertEqual(held['state'],'hold')
            results={v['id']:v for v in held['readers'][0]['results']}
            self.assertEqual(results['reading_order']['state'],'fail')
            self.assertEqual(results['annotation_return']['state'],'not_checked')
            self.assertEqual(results['large_text']['state'],'not_checked')
            self.assertFalse(results['large_text']['condition_supported'])
            evidence.write_bytes(raw_evidence.replace(b'Synthetic',b'Modified!'))
            stale=verify_matrix(book,manifest)
            self.assertEqual(stale['readers'][0]['results'][0]['state'],'stale')
            third=root/'different.epub'
            build_epub(BookSplit('Changed sample',[Chapter(0,'Chapter','Changed paragraph.')]),str(third))
            self.assertEqual(verify_matrix(third,manifest)['artifact_state'],'stale')
            self.assertEqual(book.read_bytes(),payload)
            declaration['readers'].append(row)
            write()
            with self.assertRaises(ValueError):
                verify_matrix(book,manifest)
