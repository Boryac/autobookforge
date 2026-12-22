import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest import TestCase
from hashlib import sha256
from extract_saved_html import extract_html_with_protected_rows
from review_saved_html_cleaner import evaluate_html, DECISION_SCHEMA, h

HTML = """<html><body><article>
<h1>技术札记</h1><p>请收藏本站 www.example.com</p>
<pre><code>  if x:
    print("上一章 下一章 返回目录")

    print("﻿保留原字")</code></pre>
<p>阅读 <code>  x + 1  </code> 获取结果。</p>
<p>来源：https://archive.example.org/code</p>
</article></body></html>""".encode("utf8")


def evidence():
    text, sidecar=extract_html_with_protected_rows(HTML)
    return text.encode("utf8"), (json.dumps(sidecar, ensure_ascii=True, sort_keys=True, indent=2)+"\n").encode("ascii")


class ProtectedHtmlCleanerTest(TestCase):
    def test_exact_real_markup_ranges_and_fidelity(self):
        txt,sidecar=evidence()
        report,draft=evaluate_html(HTML,txt,sidecar,"book.txt",h(HTML),
            dict(remove_ads=True,normalize_spaces=True,smart_linebreak=True,paragraph_indent=True))
        report=json.loads(report)
        self.assertEqual(report["txt_sha256"],h(txt))
        self.assertEqual(report["draft_utf8_sha256"],h(draft))
        self.assertGreater(report["protected_source_rows"],4)
        self.assertEqual(report["fidelity"]["kind"],"cleaner-fidelity-protected-review-v1")
        self.assertIn("  if x:\n    print(\"上一章 下一章 返回目录\")\n\n    print(\"﻿保留原字\")",draft.decode())
        self.assertIn("x + 1",draft.decode())
        self.assertNotIn("请收藏本站",draft.decode())
        self.assertIn("https://archive.example.org/code",draft.decode())
        raw=json.loads(sidecar);raw["ranges"][0]["end_row"]-=1
        with self.assertRaisesRegex(ValueError,"exactly match"):
            evaluate_html(HTML,txt,json.dumps(raw).encode(),"book.txt",h(HTML),{})

    def test_real_cli_preview_and_exact_acceptance_no_overwrite(self):
        with TemporaryDirectory() as temp:
            root=Path(temp); html,txt,side,report,candidate,decision,output=[root/name for name in
                ("book.html","book.txt","side.json","review.json","candidate.txt","decision.json","accepted.txt")]
            a,b=evidence();html.write_bytes(HTML);txt.write_bytes(a);side.write_bytes(b)
            cli=[sys.executable,"-B",str(Path(__file__).with_name("review_saved_html_cleaner.py"))]
            args=list(map(str,(html,txt,side,report,candidate)))
            subprocess.run(cli+["preview",*args,"--html-sha256",h(HTML),"--profile","with-ad-rules","--smart-linebreak"],check=True,capture_output=True)
            d=candidate.read_bytes();r=report.read_bytes()
            self.assertFalse(output.exists())
            decision.write_text(json.dumps({"schema":DECISION_SCHEMA,"decision":"accept",
                "html_sha256":h(HTML),"txt_sha256":h(a),"review_sha256":h(r),"candidate_sha256":h(d)}),encoding="utf8")
            candidate.write_bytes(d+b"changed")
            self.assertNotEqual(subprocess.run(cli+["accept",*args,str(decision),str(output)],capture_output=True).returncode,0)
            self.assertFalse(output.exists())
            candidate.write_bytes(d)
            subprocess.run(cli+["accept",*args,str(decision),str(output)],check=True,capture_output=True)
            self.assertEqual(output.read_bytes(),d)
            self.assertEqual(html.read_bytes(),HTML);self.assertEqual(txt.read_bytes(),a);self.assertEqual(side.read_bytes(),b)
            self.assertNotEqual(subprocess.run(cli+["accept",*args,str(decision),str(output)],capture_output=True).returncode,0)
