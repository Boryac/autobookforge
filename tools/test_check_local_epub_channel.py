from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZIP_DEFLATED, ZipFile

from autobookforge.api.artifact_channel import check_local_editorial_channel
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


CLI = Path(__file__).with_name("check_local_epub_channel.py")


class LocalEditorialChannelTest(TestCase):
    def setUp(self):
        td=TemporaryDirectory()
        self.addCleanup(td.cleanup)
        self.epub=Path(td.name,"book.epub")
        self.saved=Path(td.name,"preflight.json")
        build_epub(BookSplit("Private title",[Chapter(0,"Private chapter","Private paragraph.")]),str(self.epub))
        self.raw=self.epub.read_bytes()
        self.pin=sha256(self.raw).hexdigest()
        self.report={**check_local_editorial_channel(self.raw,self.pin),
                     "publication_approved":False,"epubcheck_run":False}

    def call(self,*args):
        result=subprocess.run([sys.executable,"-B",str(CLI),str(self.epub),*args],
                              capture_output=True,text=True,timeout=20,check=False)
        self.assertEqual(result.stderr,"")
        return result.returncode,json.loads(result.stdout)

    def save(self,report):
        self.saved.write_text(json.dumps(report),encoding="utf-8")

    def test_direct_pin_and_exact_web_report_survive_offline(self):
        self.assertEqual(self.call("--sha256",self.pin),(0,self.report))
        # Web uses documented fixed IDs/states and may persist a different object key order.
        self.save(dict(reversed(list(self.report.items()))))
        self.assertEqual(self.call("--report",str(self.saved)),(0,self.report))
        self.assertNotIn("Private",str(self.report))
        self.assertEqual(self.epub.read_bytes(),self.raw)

    def test_exact_hold_cannot_be_laundered_as_pass(self):
        fake=BytesIO()
        with ZipFile(BytesIO(self.raw)) as source, ZipFile(fake,"w",compression=ZIP_DEFLATED) as altered:
            for name in source.namelist():
                altered.writestr(name,source.read(name))
        converted=fake.getvalue()
        self.epub.write_bytes(converted)
        amended=sha256(converted).hexdigest()
        expected={**check_local_editorial_channel(converted,amended),
                  "publication_approved":False,"epubcheck_run":False}
        self.assertEqual(expected["state"],"hold")
        self.save(expected)
        self.assertEqual(self.call("--report",str(self.saved)),(1,expected))
        forged={**expected,"state":"pass","checks":[{**check,"state":"pass"} for check in expected["checks"]]}
        self.save(forged)
        self.assertEqual(self.call("--report",str(self.saved))[0],2)

    def test_refuses_changed_binary_forged_boolean_and_duplicate_json_keys(self):
        self.save(self.report)
        self.epub.write_bytes(self.raw[:-1]+bytes([self.raw[-1]^1]))
        code,out=self.call("--report",str(self.saved))
        self.assertEqual((code,out["state"]),(2,"unavailable"))
        self.assertNotIn("checks",out)
        self.epub.write_bytes(self.raw)
        self.save({**self.report,"publication_approved":0})
        self.assertEqual(self.call("--report",str(self.saved))[0],2)
        data=json.dumps(self.report).replace('"bytes":','"bytes": 0, "bytes":',1)
        self.saved.write_text(data,encoding="utf-8")
        self.assertEqual(self.call("--report",str(self.saved))[0],2)
