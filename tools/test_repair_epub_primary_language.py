from hashlib import sha256
from pathlib import Path
import json
import os
import subprocess
import sys
import re
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

from repair_epub_primary_language import apply, preview
from autobookforge.api.artifact_spine import read_epub_package_metadata
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class PrimaryLanguageRepairTest(TestCase):
    def test_actual_epub_one_opf_insertion_and_non_overwrite(self):
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            original=root/'original.epub'
            missing=root/'missing.epub'
            output=root/'repaired.epub'
            build_epub(BookSplit('Language fixture',[Chapter(0,'Chapter','Exactly this prose.')]),str(original))
            full=original.read_bytes()
            with self.assertRaises(ValueError):
                preview(original,sha256(full).hexdigest(),'zh-Hant')
            with ZipFile(original) as source,ZipFile(missing,'w') as out:
                for item in source.infolist():
                    data=source.read(item)
                    if item.filename.endswith('.opf'):
                        data,n=re.subn(rb'(?m)^[ \t]*<dc:language>[^<]+</dc:language>\r?\n',b'',data,count=1)
                        self.assertEqual(n,1)
                    out.writestr(item,data)
            old=missing.read_bytes()
            digest=sha256(old).hexdigest()
            plan=preview(missing,digest,'zh-Hant')
            self.assertEqual(plan['state'],'preview')
            self.assertFalse(output.exists())
            cli_env={k:v for k,v in os.environ.items() if k not in {'PYTHONPATH','PYTHONHOME'}}
            tool=Path(__file__).with_name('repair_epub_primary_language.py').resolve()
            result=subprocess.run([sys.executable,'-X','utf8','-B',str(tool),'preview',str(missing),
                                   '--sha256',digest,'--language','zh-Hant'],cwd=root,env=cli_env,capture_output=True)
            self.assertEqual(result.returncode,0,result.stderr)
            self.assertEqual(json.loads(result.stdout),plan)
            with self.assertRaises(ValueError):
                preview(missing,'0'*64,'zh-Hant')
            for recipe in ('0'*64,preview(missing,digest,'en-US')['accept']):
                with self.assertRaises(ValueError):
                    apply(missing,output,digest,'zh-Hant',recipe)
                self.assertFalse(output.exists())
            with self.assertRaises(ValueError):
                preview(missing,digest,'zz-QQ')
            done=apply(missing,output,digest,'zh-Hant',plan['accept'])
            repaired=output.read_bytes()
            self.assertEqual(done['output_sha256'],sha256(repaired).hexdigest())
            metadata=read_epub_package_metadata(repaired,done['output_sha256'])
            self.assertEqual(metadata.find('{http://purl.org/dc/elements/1.1/}language').text,'zh-Hant')
            with ZipFile(missing) as before,ZipFile(output) as after:
                self.assertEqual(before.namelist(),after.namelist())
                differing=[name for name in before.namelist() if before.read(name)!=after.read(name)]
                self.assertEqual(len(differing),1)
                self.assertTrue(differing[0].endswith('.opf'))
                normalized=re.sub(rb'<dc:language xmlns:dc="http://purl.org/dc/elements/1.1/">zh-Hant</dc:language>\r?\n[ \t]*',b'',after.read(differing[0]),count=1)
                self.assertEqual(normalized,before.read(differing[0]))
            self.assertEqual(missing.read_bytes(),old)
            with self.assertRaises(FileExistsError):
                apply(missing,output,digest,'zh-Hant',plan['accept'])
            self.assertEqual(output.read_bytes(),repaired)
