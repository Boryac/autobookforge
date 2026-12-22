import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest import TestCase
from review_author_protected_txt import evaluate_author, h, SCOPE, DECISION, encode

RAW=("\ufeff\ufeff第一章 诗与剧\r\n\r\n请收藏本站 www.example.com\r\n春江潮水连海平\r\n"
     "海上明月共潮生\r\n\r\n甲：  等一等\r\n乙：  别急\r\n\r\n\t x² + y²\r\n= r²\r\n").encode("utf8")
SCOPE_BYTES=encode({"schema":SCOPE,"source_sha256":h(RAW),"ranges":[
    {"start_row":1,"end_row":1,"kind":"verbatim"},{"start_row":4,"end_row":6,"kind":"poetry"},
    {"start_row":7,"end_row":8,"kind":"script"},{"start_row":10,"end_row":11,"kind":"formula"}]})
OPTIONS=dict(remove_ads=True,normalize_spaces=True,smart_linebreak=True,paragraph_indent=True)


class AuthorProtectedTxt(TestCase):
    def test_actual_literal_map_and_authored_feff(self):
        review,draft=evaluate_author(RAW,SCOPE_BYTES,"play.txt",OPTIONS)
        data=json.loads(review)
        text=draft.decode("utf-8-sig")
        self.assertTrue(text.startswith("\ufeff"))
        self.assertTrue(data["candidate_transport_bom"])
        self.assertIn("春江潮水连海平\n海上明月共潮生\n\n甲：  等一等\n乙：  别急",text)
        self.assertIn("\t x² + y²\n= r²",text)
        self.assertNotIn("请收藏本站",text)
        self.assertEqual(data["protected_source_rows"],8)
        self.assertEqual(data["candidate_sha256"],h(draft))
        wrong=json.loads(SCOPE_BYTES);wrong["source_sha256"]="0"*64
        with self.assertRaisesRegex(ValueError,"exact author-protected"):
            evaluate_author(RAW,encode(wrong),"play.txt",OPTIONS)

    def test_real_cli_requires_exact_review_and_candidate(self):
        with TemporaryDirectory() as temp:
            root=Path(temp);src,scope,review,candidate,decision,output=[root/name for name in
                ("play.txt","scope.json","review.json","candidate.txt","decision.json","accepted.txt")]
            src.write_bytes(RAW);scope.write_bytes(SCOPE_BYTES)
            cli=[sys.executable,"-B",str(Path(__file__).with_name("review_author_protected_txt.py"))]
            args=list(map(str,(src,scope,review,candidate)))
            subprocess.run(cli+["preview",*args,"--profile","with-ad-rules","--smart-linebreak","--normalize-spaces"],check=True,capture_output=True)
            r=review.read_bytes();c=candidate.read_bytes()
            decision.write_bytes(encode({"schema":DECISION,"decision":"accept","source_sha256":h(RAW),
                "scope_sha256":h(SCOPE_BYTES),"report_sha256":h(r),"candidate_sha256":h(c)}))
            candidate.write_bytes(c+b"changed")
            self.assertNotEqual(subprocess.run(cli+["accept",*args,str(decision),str(output)],capture_output=True).returncode,0)
            self.assertFalse(output.exists())
            candidate.write_bytes(c)
            subprocess.run(cli+["accept",*args,str(decision),str(output)],check=True,capture_output=True)
            self.assertEqual(output.read_bytes(),c)
            self.assertEqual(src.read_bytes(),RAW)
            self.assertNotEqual(subprocess.run(cli+["accept",*args,str(decision),str(output)],capture_output=True).returncode,0)
