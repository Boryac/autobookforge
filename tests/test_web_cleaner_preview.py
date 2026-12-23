import ast
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from threading import BoundedSemaphore
from types import SimpleNamespace
import unittest
from unittest.mock import patch


ROOT=Path(__file__).resolve().parents[1]
BODY=("\ufeff第一章 夜雨\r\n\r\n原稿私密内容。\r\n请记住本站域名：www.example.com\r\n远处还有一束光。\r\n").encode()
FLAGS={"remove_ads":True,"normalize_spaces":False,"smart_linebreak":False,"paragraph_indent":False}


def load():
    from autobookforge.api import cleaner_preview_upload as adapter
    return adapter


def route(adapter,path="/cleaner-preview"):
    class HTTPException(Exception):
        def __init__(self,*,status_code,detail):
            self.status_code=status_code
            super().__init__(detail)
    source=ROOT/"src/autobookforge/api/routes.py"
    tree=ast.parse(source.read_text(encoding="utf-8"))
    endpoint=next(node for node in tree.body if isinstance(node,ast.FunctionDef) and any(
        isinstance(dec,ast.Call) and getattr(dec.func,"attr",None)=="post"
        and dec.args[0].value==path for dec in node.decorator_list))
    endpoint.decorator_list=[]
    env={"File":lambda default:default,"Form":lambda default:default,"UploadFile":SimpleNamespace,
         "HTTPException":HTTPException,"CleanerPreviewBusy":adapter.CleanerPreviewBusy,
         "preview_uploaded_cleaner":adapter.preview_uploaded_cleaner,
         "Response":lambda **kwargs:SimpleNamespace(**kwargs)}
    if path != "/cleaner-preview":
        env.update(CleanerDraftChanged=adapter.CleanerDraftChanged,
                   download_uploaded_cleaner=adapter.download_uploaded_cleaner)
    if path == "/cleaner-preview/selected-copy":
        from autobookforge.core.cleaner_selective_copy import MAX_DECISION_BYTES
        env.update(selected_uploaded_cleaner_copy=adapter.selected_uploaded_cleaner_copy,
                   sha256=sha256, BytesIO=BytesIO, MAX_DECISION_BYTES=MAX_DECISION_BYTES)
    if path == "/cleaner-preview/protected":
        env.update(preview_uploaded_literal_whitelist=adapter.preview_uploaded_literal_whitelist)
    if path == "/cleaner-preview/protected/draft":
        env.update(download_uploaded_literal_whitelist_draft=adapter.download_uploaded_literal_whitelist_draft)
    exec(compile(ast.Module(body=[endpoint],type_ignores=[]),str(source),"exec"),env)
    return env[endpoint.name],HTTPException


class WebCleanerPreviewTest(unittest.TestCase):
    def test_selected_copy_route_contract_sends_only_exact_approved_txt_body(self):
        from test_cleaner_selective_copy import encode, review_manifest, BOM

        adapter = load()
        endpoint, error = route(adapter, "/cleaner-preview/selected-copy")
        raw = BOM + " 甲😀  \r\n不动的原稿\r 乙  \n末行不换行".encode("utf8")
        file = lambda: SimpleNamespace(file=BytesIO(raw), filename="private.txt")
        preview = adapter.preview_uploaded_cleaner(BytesIO(raw), "private.txt")
        report = preview["report"]
        declared = encode(review_manifest(report, ["accept", "reject"]))
        options = {
            "source_sha256": report["source_sha256"],
            "draft_utf8_sha256": report["draft_utf8_sha256"],
            "download_receipt": preview["draft_download_receipt"],
        }
        decisions = lambda payload=declared: SimpleNamespace(file=BytesIO(payload), filename="private-notes.json")
        response = endpoint(file(), decisions(), confirmed=True, **options)
        expected = BOM + "甲😀\r\n不动的原稿\r 乙  \n末行不换行".encode("utf8")
        self.assertEqual(response.content, expected)
        self.assertEqual(response.media_type, "text/plain")
        self.assertEqual(response.headers["Content-Length"], str(len(expected)))
        self.assertEqual(response.headers["Cache-Control"], "no-store")
        self.assertEqual(response.headers["X-Cleaner-Copy-State"], "reviewed-selected-copy")
        self.assertEqual(response.headers["X-Source-SHA256"], report["source_sha256"])
        self.assertEqual(response.headers["X-Draft-SHA256"], report["draft_utf8_sha256"])
        self.assertEqual(response.headers["X-Decisions-SHA256"], sha256(declared).hexdigest())
        self.assertEqual(response.headers["X-Selected-Copy-SHA256"], sha256(expected).hexdigest())
        self.assertNotIn("private", response.headers["Content-Disposition"])
        self.assertNotIn(options["download_receipt"], str(response.headers))
        with self.assertRaises(error) as held:
            endpoint(file(), decisions(), **options)
        self.assertEqual(held.exception.status_code, 400)
        with self.assertRaises(error) as held:
            endpoint(file(), decisions(), confirmed=True, **{**options, "download_receipt": "0" * 64})
        self.assertEqual(held.exception.status_code, 409)
        with self.assertRaises(error) as held:
            endpoint(file(), decisions(b"x" * (32 * 1024 + 1)), confirmed=True, **options)
        self.assertEqual(held.exception.status_code, 400)
        with (lock := BoundedSemaphore(1)), patch.object(adapter, "_SLOT", lock), self.assertRaises(error) as held:
            endpoint(file(), decisions(), confirmed=True, **options)
        self.assertEqual(held.exception.status_code, 429)


    def test_protected_preview_route_exact_whitelist_metadata_only_and_shared_slot(self):
        from test_cleaner_literal_whitelist import declaration

        adapter = load()
        endpoint, error = route(adapter, "/cleaner-preview/protected")
        raw = ("\ufeff原稿\r\n  私密[A.*] 必须保留  \r"
               "请记住本站域名：www.example.com\n尾段。").encode("utf8")
        stated = declaration(raw, ["私密[A.*]"])
        source = lambda body=raw: SimpleNamespace(file=BytesIO(body), filename="private-source.txt")
        scope = lambda body=stated: SimpleNamespace(file=BytesIO(body), filename="private-scope.json")
        response = endpoint(source(), scope(), remove_ads=True)
        report = response["report"]
        self.assertEqual(response["schema"], "autobookforge.web-cleaner-protected-preview.v1")
        self.assertEqual(response["source_bytes"], len(raw))
        self.assertGreater(response["draft_bytes"], 0)
        self.assertEqual(report["source_sha256"], sha256(raw).hexdigest())
        self.assertEqual(report["scope_sha256"], sha256(stated).hexdigest())
        self.assertEqual(report["protected_source_rows"], [2])
        self.assertEqual(report["protected_row_mapping"], [{"source_row": 2, "draft_row": 2}])
        self.assertFalse(response["export_created"])
        self.assertFalse(response["llm_used"])
        self.assertNotIn("draft_download_receipt", response)
        for secret in ("私密[A.*]", "必须保留", "example.com", "private-source.txt", "private-scope.json"):
            self.assertNotIn(secret, json.dumps(response, ensure_ascii=False))
        for invalid_source, invalid_scope in (
            (source(raw.replace("尾段".encode(), "另段".encode())), scope()),
            (source(), scope(b"x" * (32 * 1024 + 1))),
        ):
            with self.assertRaises(error) as held:
                endpoint(invalid_source, invalid_scope, remove_ads=True)
            self.assertEqual(held.exception.status_code, 400)
            self.assertNotIn("私密", str(held.exception))
        with (lock := BoundedSemaphore(1)), patch.object(adapter,"_SLOT",lock), self.assertRaises(error) as busy:
            endpoint(source(), scope(), remove_ads=True)
        self.assertEqual(busy.exception.status_code, 429)



    def test_explicit_protected_draft_is_purpose_bound_and_deterministically_replayed(self):
        from autobookforge.api import cleaner_preview_upload as adapter
        from test_cleaner_literal_whitelist import declaration, BOM

        raw = BOM + "原稿\r\n  私密[A.*] 必须保留  \r广告外的尾段。".encode("utf8")
        scope = declaration(raw, ["私密[A.*]"])
        preview = adapter.preview_uploaded_literal_whitelist(BytesIO(raw), "fixture.txt", BytesIO(scope))
        report = preview["report"]
        token = preview["protected_draft_download_receipt"]
        self.assertRegex(token, "^[0-9a-f]{64}$")
        self.assertNotIn("draft_download_receipt", preview)
        args = {
            "source_sha256": report["source_sha256"], "scope_sha256": report["scope_sha256"],
            "draft_utf8_sha256": report["draft_utf8_sha256"], "protected_download_receipt": token,
        }
        def download(body=raw, name="fixture.txt", terms=scope, confirmed=True, **overrides):
            return adapter.download_uploaded_literal_whitelist_draft(
                BytesIO(body), name, BytesIO(terms), confirmed=confirmed,
                **{**args, **overrides},
            )
        output = download()
        self.assertEqual(output, BOM + "原稿\n  私密[A.*] 必须保留  \n广告外的尾段。".encode("utf8"))
        self.assertEqual(sha256(output).hexdigest(), report["draft_utf8_sha256"])
        ordinary = adapter.preview_uploaded_cleaner(BytesIO(raw), "fixture.txt")
        same_terms_different_json = json.dumps(json.loads(scope), ensure_ascii=False, indent=2).encode("utf8")
        other = declaration(raw, ["必须保留"])
        self.assertEqual(adapter.preview_uploaded_literal_whitelist(BytesIO(raw), "fixture.txt", BytesIO(other))
                         ["report"]["draft_utf8_sha256"], report["draft_utf8_sha256"])
        for overrides in (
            {"body": raw.replace("尾段".encode(), "另段".encode())},
            {"name": "fixture-rename.txt"}, {"terms": other}, {"terms": same_terms_different_json},
            {"normalize_spaces": True}, {"protected_download_receipt": ordinary["draft_download_receipt"]},
            {"protected_download_receipt": "0" * 64}, {"scope_sha256": "0" * 64},
        ):
            with self.subTest(overrides=overrides), self.assertRaises((ValueError, adapter.CleanerDraftChanged)):
                download(**overrides)
        with self.assertRaises(ValueError):
            download(confirmed=False)
        with patch.object(adapter, "_DOWNLOAD_KEY", b"synthetic restart"), self.assertRaises(adapter.CleanerDraftChanged):
            download()
        with self.assertRaises(adapter.CleanerDraftChanged):
            adapter.verify_uploaded_cleaner(
                BytesIO(raw), "fixture.txt", source_sha256=ordinary["report"]["source_sha256"],
                draft_utf8_sha256=ordinary["report"]["draft_utf8_sha256"], download_receipt=token,
            )

    def test_protected_preview_never_issues_download_receipt_for_no_change_or_truncated(self):
        from autobookforge.api import cleaner_preview_upload as adapter
        from test_cleaner_literal_whitelist import declaration

        same = b"ORIGINAL"
        report = adapter.preview_uploaded_literal_whitelist(
            BytesIO(same), "fixture.txt", BytesIO(declaration(same, ["ORIGINAL"])),
        )
        self.assertEqual(report["report"]["source_sha256"], report["report"]["draft_utf8_sha256"])
        self.assertIsNone(report["protected_draft_download_receipt"])
        long = ("\n".join(line for n in range(70) for line in (f"  DRAFT_{n:02}  ", f"ANCHOR_{n:02}"))
                + "\n HOLD ME ").encode()
        report = adapter.preview_uploaded_literal_whitelist(
            BytesIO(long), "fixture.txt", BytesIO(declaration(long, ["HOLD ME"])),
        )
        self.assertTrue(report["report"]["truncated"])
        self.assertIsNone(report["protected_draft_download_receipt"])



    def test_protected_draft_route_serves_only_confirmed_exact_unapproved_txt(self):
        from test_cleaner_literal_whitelist import declaration, BOM

        adapter = load()
        endpoint, error = route(adapter, "/cleaner-preview/protected/draft")
        raw = BOM + "原稿\r\n  私密[P] 校改保护  \r尾行".encode()
        manifest = declaration(raw, ["私密[P]"])
        source = lambda: SimpleNamespace(file=BytesIO(raw),filename="private.txt")
        scope = lambda: SimpleNamespace(file=BytesIO(manifest),filename="private-scope.json")
        preview = adapter.preview_uploaded_literal_whitelist(BytesIO(raw), "private.txt", BytesIO(manifest))
        report = preview["report"]
        receipt = {
            "source_sha256": report["source_sha256"], "scope_sha256": report["scope_sha256"],
            "draft_utf8_sha256": report["draft_utf8_sha256"],
            "protected_download_receipt": preview["protected_draft_download_receipt"],
        }
        response = endpoint(source(),scope(),confirmed=True,**receipt)
        expected = BOM + "原稿\n  私密[P] 校改保护  \n尾行".encode()
        self.assertEqual(response.content,expected)
        self.assertEqual(response.media_type,"text/plain")
        self.assertEqual(response.headers["Cache-Control"],"no-store")
        self.assertEqual(response.headers["Content-Length"],str(len(expected)))
        self.assertEqual(response.headers["X-Cleaner-Draft-State"],"protected-unapproved")
        self.assertEqual(response.headers["X-Source-SHA256"],receipt["source_sha256"])
        self.assertEqual(response.headers["X-Scope-SHA256"],receipt["scope_sha256"])
        self.assertEqual(response.headers["X-Draft-SHA256"],sha256(expected).hexdigest())
        self.assertNotIn("private",response.headers["Content-Disposition"])
        self.assertNotIn(receipt["protected_download_receipt"],str(response.headers))
        with self.assertRaises(error) as held:
            endpoint(source(),scope(),**receipt)
        self.assertEqual(held.exception.status_code,400)
        with self.assertRaises(error) as held:
            endpoint(source(),scope(),confirmed=True,**{**receipt,"scope_sha256":"0"*64})
        self.assertEqual(held.exception.status_code,409)


    def test_exact_route_uses_same_bounded_report_without_files_or_echo(self):
        adapter=load()
        from autobookforge.core.cleaner_fidelity import evaluate
        endpoint,_=route(adapter)
        local_report,draft=evaluate(BODY,"memo.txt",**FLAGS)
        source=BytesIO(BODY)
        response=endpoint(SimpleNamespace(file=source,filename="memo.txt"),**FLAGS)
        self.assertEqual(response["report"],local_report)
        self.assertEqual(response["report"]["source_sha256"],sha256(BODY).hexdigest())
        self.assertEqual(response["report"]["draft_utf8_sha256"],sha256(draft).hexdigest())
        self.assertEqual(response["source_bytes"],len(BODY))
        self.assertEqual(response["draft_bytes"],len(draft))
        self.assertFalse(response["export_created"])
        self.assertFalse(response["llm_used"])
        self.assertEqual(source.getvalue(),BODY)
        self.assertEqual(response["report"]["production_cleaner_stats"]["ads_removed"],1)
        span,=response["report"]["changed_spans"]
        self.assertEqual((span["alignment"],span["source"]["first_line"]),("delete",4))
        self.assertNotIn("私密",json.dumps(response,ensure_ascii=False))
        self.assertNotIn("example.com",json.dumps(response,ensure_ascii=False))
        self.assertFalse(endpoint(SimpleNamespace(file=BytesIO(BODY),filename="memo.txt"),
                                  **{**FLAGS,"remove_ads":False})["report"]["production_cleaner_stats"]["ads_removed"])

    def test_admission_byte_line_filename_and_single_in_flight_bounds(self):
        adapter=load()
        endpoint,error=route(adapter)
        for invalid,name in ((b"","memo.txt"),(b"\xff","memo.txt"),(b"a\x00b","memo.txt"),
                             (b"a"*(512*1024+1),"memo.txt"),(b"text\n"*2401,"memo.txt"),
                             (b"one\n","../memo.txt"),(b"one","m.pdf")):
            with self.assertRaises(error) as held:
                endpoint(SimpleNamespace(file=BytesIO(invalid),filename=name),**FLAGS)
            self.assertEqual(held.exception.status_code,400)
        lock=BoundedSemaphore(1)
        with lock, patch.object(adapter,"_SLOT",lock), self.assertRaises(error) as busy:
            endpoint(SimpleNamespace(file=BytesIO(BODY),filename="memo.txt"),**FLAGS)
        self.assertEqual(busy.exception.status_code,429)

    def test_locator_report_caps_groups_instead_of_returning_entire_text(self):
        adapter=load()
        body="\n".join(row for i in range(70) for row in (f"Anchor {i}.",f"Text with  extra spaces {i}.")).encode()
        response=adapter.preview_uploaded_cleaner(BytesIO(body),"memo.txt",**{**FLAGS,"normalize_spaces":True})
        report=response["report"]
        self.assertEqual(report["changed_span_count"],70)
        self.assertEqual(len(report["changed_spans"]),64)
        self.assertTrue(report["truncated"])
        self.assertNotIn("Anchor",str(response))

    def test_explicit_download_only_for_current_signed_source_options_and_draft(self):
        adapter=load()
        preview,_=route(adapter)
        download,error=route(adapter,"/cleaner-preview/draft")
        input_file=lambda raw=BODY, name="memo.txt": SimpleNamespace(file=BytesIO(raw),filename=name)
        initial=preview(input_file(),**FLAGS)
        report=initial["report"]
        gate={"source_sha256":report["source_sha256"],"draft_utf8_sha256":report["draft_utf8_sha256"],
              "download_receipt":initial["draft_download_receipt"]}
        self.assertRegex(gate["download_receipt"],"^[0-9a-f]{64}$")
        response=download(input_file(),**gate,**FLAGS)
        from autobookforge.core.cleaner_fidelity import evaluate
        expected_report,expected_bytes=evaluate(BODY,"memo.txt",**FLAGS)
        self.assertEqual(response.content,expected_bytes)
        self.assertEqual(sha256(response.content).hexdigest(),expected_report["draft_utf8_sha256"])
        self.assertEqual(response.headers["Cache-Control"],"no-store")
        self.assertEqual(response.headers["X-Cleaner-Draft-State"],"unapproved")
        self.assertIn("cleaner-draft-unapproved-",response.headers["Content-Disposition"])
        self.assertNotIn("memo.txt",response.headers["Content-Disposition"])
        with self.assertRaises(error) as held:
            download(input_file(),**gate,**{**FLAGS,"paragraph_indent":True})
        self.assertEqual(held.exception.status_code,409)
        # A different option must not be accepted even when its output bytes are identical.
        same_draft=evaluate(BODY,"memo.txt",**{**FLAGS,"normalize_spaces":True})[1]
        self.assertEqual(same_draft,expected_bytes)
        with self.assertRaises(error) as denied:
            download(input_file(),**gate,**{**FLAGS,"normalize_spaces":True})
        self.assertEqual(denied.exception.status_code,409)
        with patch.object(adapter,"_DOWNLOAD_KEY",b"restart"*5), self.assertRaises(error) as expired:
            download(input_file(),**gate,**FLAGS)
        self.assertEqual(expired.exception.status_code,409)
        for req,fault in (
            (input_file(BODY+b"\n"),{}),(input_file(name="moved.txt"),{}),
            (input_file(),{"download_receipt":"0"*64}),
            (input_file(),{"source_sha256":"0"*64}),
            (input_file(),{"draft_utf8_sha256":"0"*64}),
        ):
            with self.assertRaises(error) as denied:
                download(req,**{**gate,**fault},**FLAGS)
            self.assertEqual(denied.exception.status_code,409)

    def test_existing_draft_source_name_can_never_be_the_suggested_name(self):
        adapter=load()
        preview,_=route(adapter)
        download,_=route(adapter,"/cleaner-preview/draft")
        first=preview(SimpleNamespace(file=BytesIO(BODY),filename="original.txt"),**FLAGS)
        guessed=f'cleaner-draft-unapproved-{first["report"]["draft_utf8_sha256"][:12]}.txt'
        second=preview(SimpleNamespace(file=BytesIO(BODY),filename=guessed),**FLAGS)
        report=second["report"]
        response=download(SimpleNamespace(file=BytesIO(BODY),filename=guessed),**FLAGS,
            source_sha256=report["source_sha256"],draft_utf8_sha256=report["draft_utf8_sha256"],
            download_receipt=second["draft_download_receipt"])
        self.assertEqual(response.headers["Content-Disposition"],f'attachment; filename="copy-{guessed}"')

    def test_download_uses_same_single_slot_and_refuses_empty_candidate(self):
        adapter=load()
        preview,_=route(adapter)
        download,error=route(adapter,"/cleaner-preview/draft")
        empty=SimpleNamespace(file=BytesIO("上一章 下一章 返回目录".encode()),filename="only.txt")
        result=preview(empty,**FLAGS)
        self.assertEqual(result["draft_bytes"],0)
        self.assertIsNone(result["draft_download_receipt"])
        initial=preview(SimpleNamespace(file=BytesIO(BODY),filename="memo.txt"),**FLAGS)
        report=initial["report"]
        lock=BoundedSemaphore(1)
        with lock, patch.object(adapter,"_SLOT",lock),self.assertRaises(error) as busy:
            download(SimpleNamespace(file=BytesIO(BODY),filename="memo.txt"),**FLAGS,
                     source_sha256=report["source_sha256"],draft_utf8_sha256=report["draft_utf8_sha256"],
                     download_receipt=initial["draft_download_receipt"])
        self.assertEqual(busy.exception.status_code,429)
