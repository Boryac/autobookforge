import ast
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import BoundedSemaphore
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api import cleaner_export_upload as adapter, cleaner_preview_upload as preview
from autobookforge.core.cleaner_fidelity import evaluate
from autobookforge.core.confirmed_chapter_scope import SCHEMA

ROOT = Path(__file__).resolve().parents[1]
RAW=("第一章 夜雨\r\n\r\n请收藏本站 www.example.com\r\n\r\n他推开窗，看见远处的\r\n街灯还亮着。\r\n\r\n上一章 下一章 返回目录\r\n\r\n"
     "第二章 手札\r\n\r\n代码例：\r\n\r\n~~~text\r\n  <ref>&  \r\n\r\n  上一章 下一章 返回目录\r\n~~~\r\n\r\n来源：https://archive.example.org/entry\r\n").encode("utf8")
OPTIONS = {"remove_ads": True, "smart_linebreak": True, "paragraph_indent": False, "normalize_spaces": False}
HEADINGS = {"第一章 夜雨", "第二章 手札"}


class HTTPException(Exception):
    def __init__(self, *, status_code, detail):
        self.status_code = status_code
        super().__init__(detail)


def blob(body, name):
    return SimpleNamespace(file=BytesIO(body), filename=name)


def endpoint():
    route = ROOT/"src/autobookforge/api/routes.py"
    tree = ast.parse(route.read_text(encoding="utf-8"))
    fn = next(node for node in tree.body if isinstance(node,ast.FunctionDef) and node.name=="download_reviewed_cleaner_epub")
    fn.decorator_list = []
    env = {"File":lambda value:value, "Form":lambda value:value, "UploadFile":SimpleNamespace,
           "Response":lambda **kwargs:SimpleNamespace(**kwargs), "HTTPException":HTTPException,
           "CleanerPreviewBusy":preview.CleanerPreviewBusy, "CleanerDraftChanged":preview.CleanerDraftChanged,
           "export_uploaded_reviewed_cleaner":adapter.export_uploaded_reviewed_cleaner}
    exec(compile(ast.Module(body=[fn],type_ignores=[]),str(route),"exec"),env)
    return env[fn.name]


def encode(value):
    return json.dumps(value,ensure_ascii=False).encode()


class WebCleanerExportTest(unittest.TestCase):
    def test_actual_approved_export_uses_exact_current_candidate_no_second_clean(self):
        name = "book.txt"
        initial = preview.preview_uploaded_cleaner(BytesIO(RAW), name, **OPTIONS)
        report, candidate = evaluate(RAW, name, **OPTIONS)
        self.assertEqual(initial["report"],report)
        chapters = [{"line":i+1,"heading":row} for i,row in enumerate(candidate.decode().split("\n")) if row in HEADINGS]
        self.assertEqual(len(chapters),2)
        scope = {"schema":SCHEMA,"source_sha256":report["draft_utf8_sha256"],"chapters":chapters,"protected_ranges":[]}
        exact = encode(scope)
        call = endpoint()
        def run(body=RAW, selected=exact, filename=name, **override):
            return call(blob(body,filename), blob(selected,"chapters.json"),
                        **{**OPTIONS,"title":"清洗校验","author":"示例作者","confirmed":True,
                           "source_sha256":report["source_sha256"], "draft_utf8_sha256":report["draft_utf8_sha256"],
                           "download_receipt":initial["draft_download_receipt"], **override})
        with TemporaryDirectory() as directory:
            tmp = Path(directory)
            with patch.object(adapter,"TemporaryDirectory",side_effect=lambda **kw:TemporaryDirectory(dir=tmp,**kw)):
                for changes, code in (
                    ({"confirmed":False},400),({"title":""},400),
                    ({"body":RAW+b"\nchanged."},409),({"filename":"other.txt"},409),({"remove_ads":False},409),
                    ({"download_receipt":"0"*64},409),({"selected":b"x"*(32*1024+1)},400),
                    ({"selected":encode(scope|{"source_sha256":"0"*64})},400),
                    ({"selected":encode(scope|{"chapters":[chapters[0],chapters[1]|{"heading":"unmatched"}]})},400),
                    ({"selected":encode(scope|{"protected_ranges":[{"start_line":3,"end_line":3,"kind":"other"}]})},400),
                ):
                    with self.subTest(changes=tuple(changes)),self.assertRaises(HTTPException) as held:
                        run(**changes)
                    self.assertEqual(held.exception.status_code,code)
                    self.assertEqual(list(tmp.iterdir()),[])
                lock = BoundedSemaphore(1)
                with lock,patch.object(adapter,"_EXPORT_SLOT",lock),self.assertRaises(HTTPException) as busy:
                    run()
                self.assertEqual(busy.exception.status_code,429)
                with patch.object(preview,"evaluate",wraps=evaluate) as called:
                    response = run()
                    self.assertEqual(called.call_count,1)
                self.assertEqual(list(tmp.iterdir()),[])
        self.assertEqual(response.media_type,"application/epub+zip")
        header = response.headers
        for key, expected in {"X-Source-SHA256":sha256(RAW).hexdigest(),
                              "X-Draft-SHA256":sha256(candidate).hexdigest(),
                              "X-Scope-SHA256":sha256(exact).hexdigest(),
                              "X-EPUB-SHA256":sha256(response.content).hexdigest(),
                              "X-Chapter-Count":"2","X-Second-Cleaning":"false",
                              "X-Publication-Approved":"false","Cache-Control":"no-store","Content-Length":str(len(response.content))}.items():
            self.assertEqual(header[key],expected)
        self.assertNotIn("夜路",str(header))
        with ZipFile(BytesIO(response.content)) as archive:
            a,b = [ET.fromstring(archive.read(f"EPUB/chap_{index:04d}.xhtml")) for index in range(2)]
            self.assertIn("他推开窗，看见远处的街灯还亮着。", "".join(a.itertext()))
            self.assertNotIn("www.example.com","".join(a.itertext()))
            self.assertNotIn("返回目录","".join(a.itertext()))
            self.assertEqual(b.find(".//{*}pre/{*}code").text,"  <ref>&  \n\n  上一章 下一章 返回目录\n")
            self.assertIn("https://archive.example.org/entry","".join(b.itertext()))

    def test_unchanged_or_truncated_never_export_even_if_confirmed(self):
        repeated = "第一章 甲\n" + "\n".join(
            f"独立正文记录第{i}项。\n请记住本站域名：www.example.com" for i in range(90)
        ) + "\n第二章 乙\n另一处独立正文。\n"
        for raw, options, expected in (
            (b"First\n\nOrdinary text.\nSecond\n\nMore text.",{},False),
            (repeated.encode(),{"remove_ads":True},True),
        ):
            with self.subTest(truncated=expected):
                name="book.txt"
                result=preview.preview_uploaded_cleaner(BytesIO(raw),name,**options)
                report=result["report"]
                self.assertIs(report["truncated"],expected)
                if not expected:
                    self.assertEqual(report["source_sha256"],report["draft_utf8_sha256"])
                with patch.object(adapter,"TemporaryDirectory") as directory,self.assertRaises(HTTPException) as held:
                    endpoint()(blob(raw,name),blob(b"{}","chapters.json"),confirmed=True,title="书名",author="编者",
                               source_sha256=report["source_sha256"],draft_utf8_sha256=report["draft_utf8_sha256"],
                               download_receipt=result["draft_download_receipt"],**options)
                self.assertEqual(held.exception.status_code,400)
                directory.assert_not_called()
