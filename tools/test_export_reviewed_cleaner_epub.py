import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest import TestCase
from xml.etree import ElementTree as ET
from zipfile import ZipFile
from autobookforge.core.cleaner_fidelity import evaluate
from approve_cleaner_draft import SCHEMA
from export_reviewed_cleaner_epub import h
from review_cross_chapter_repetition import SCHEMA as SCOPE

RAW=("第一章 夜雨\r\n\r\n请收藏本站 www.example.com\r\n\r\n他推开窗，看见远处的\r\n街灯还亮着。\r\n\r\n上一章 下一章 返回目录\r\n\r\n"
     "第二章 手札\r\n\r\n代码例：\r\n\r\n~~~text\r\n  <ref>&  \r\n\r\n  上一章 下一章 返回目录\r\n~~~\r\n\r\n来源：https://archive.example.org/entry\r\n").encode("utf8")
def enc(item):
    return (json.dumps(item,ensure_ascii=True,indent=2)+"\n").encode("utf8")

class ReviewedCleanerEpubTest(TestCase):
    def test_actual_approved_source_export_avoids_second_clean_and_preserves_code(self):
        with TemporaryDirectory() as tmp:
            root=Path(tmp);source,review,decision,candidate,scope,out=[root/name for name in
                ("book.txt","review.json","decision.json","candidate.txt","scope.json","edition.epub")]
            source.write_bytes(RAW)
            report,output=evaluate(RAW,source.name,remove_ads=True,smart_linebreak=True,paragraph_indent=False)
            review.write_bytes(enc(report));candidate.write_bytes(output)
            decision.write_bytes(enc({"schema":SCHEMA,"decision":"accept","source_sha256":h(RAW),
                "report_sha256":h(review.read_bytes()),"draft_utf8_sha256":h(output)}))
            lines=output.decode("utf8").splitlines()
            rows=[{"line":i+1,"heading":line} for i,line in enumerate(lines) if line in ("第一章 夜雨","第二章 手札")]
            scope.write_bytes(enc({"schema":SCOPE,"source_sha256":h(output),"chapters":rows,"protected_ranges":[]}))
            cmd=[sys.executable,"-B",str(Path(__file__).with_name("export_reviewed_cleaner_epub.py")),
                 *map(str,(source,review,decision,candidate,scope,out)),"--title","清洗校样","--author","示例作者"]
            run=subprocess.run(cmd,check=True,capture_output=True)
            receipt=json.loads(run.stdout)
            self.assertFalse(receipt["publication_approved"]);self.assertFalse(receipt["second_cleaning_performed"])
            self.assertEqual(receipt["chapter_count"],2);self.assertEqual(receipt["epub_sha256"],h(out.read_bytes()))
            with ZipFile(out) as z:
                docs=[ET.fromstring(z.read(f"EPUB/chap_{i:04d}.xhtml")) for i in range(2)]
                first="".join(docs[0].itertext())
                self.assertIn("他推开窗，看见远处的街灯还亮着。",first)
                self.assertNotIn("请收藏本站",first);self.assertNotIn("上一章 下一章 返回目录",first)
                code=docs[1].find(".//{*}pre/{*}code")
                self.assertEqual(code.text,"  <ref>&  \n\n  上一章 下一章 返回目录\n")
                self.assertIn("https://archive.example.org/entry","".join(docs[1].itertext()))
            self.assertEqual(source.read_bytes(),RAW);self.assertEqual(candidate.read_bytes(),output)
            self.assertNotEqual(subprocess.run(cmd,capture_output=True).returncode,0)
