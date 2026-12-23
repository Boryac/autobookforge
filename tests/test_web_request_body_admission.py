from __future__ import annotations

import ast
import importlib.util
from pathlib import Path
import unittest
from unittest.mock import patch

from autobookforge.api import request_body_admission as gate


def request(body=b"",more=False):
    return {"type":"http.request","body":body,"more_body":more}


def scope(path="/api/upload",headers=(),root="",method="POST"):
    return {"type":"http","method":method,"path":path,"root_path":root,"headers":list(headers),
            "http_version":"1.1","scheme":"http","query_string":b"",
            "client":("127.0.0.1",1234),"server":("127.0.0.1",8000)}


class AdmissionTest(unittest.IsolatedAsyncioTestCase):
    async def drive(self,app,location,received):
        events=[]
        reads=[]
        async def receive():
            event=received[len(reads)]
            reads.append(event)
            return event
        async def send(event):
            events.append(event)
        await app(location,receive,send)
        return events,reads

    async def test_content_length_early_refusal_and_unrelated_path(self):
        entered=[]
        async def app(location,receive,send):
            entered.append(location["path"])
            await send({"type":"http.response.start","status":204})
            await send({"type":"http.response.body"})
        mw=gate.UploadBodyAdmission(app)
        for headers,expected in [([(b"content-length",b"9"*5000)],413),
                                 ([(b"content-length",b"3"),(b"content-length",b"3")],400),
                                 ([(b"content-length",b"+2")],400),
                                 ([(b"content-length",b"1,2")],400)]:
            events,reads=await self.drive(mw,scope(headers=headers),[])
            self.assertEqual((events[0]["status"],len(events),reads,entered),(expected,2,[],[]))
        for location in (scope("/api/upload-other"),scope("/api/jobs/id/artifact-delivery-preflight"),
                         scope(method="GET"),scope("/api/convert-local")):
            location["headers"]=[(b"content-length",b"9"*5000)]
            events,reads=await self.drive(mw,location,[])
            self.assertEqual(events[0]["status"],204)
            self.assertEqual(reads,[])

    async def test_incremental_cap_early_release_and_parser_error_translation(self):
        passed=[]
        closed=[]
        class FakeParserError(Exception):
            pass
        async def app(location,receive,send):
            try:
                while True:
                    chunk=await receive()
                    passed.append(chunk)
                    if not chunk["more_body"]:
                        break
            except FakeParserError:
                closed.append("partial spool")
                await send({"type":"http.response.start","status":400})
                await send({"type":"http.response.body","body":b"parser detail not forwarded"})
                return
            await send({"type":"http.response.start","status":200})
            await send({"type":"http.response.body","body":b"ok"})
        mw=gate.UploadBodyAdmission(app,overflow_error=FakeParserError)
        with patch.object(gate,"_UPLOAD_BYTES",5):
            chunks=[request(b"123",True),request(b"456",True),request(b"never drain")]
            underreported=scope("/prefix/api/upload/",[(b"content-length",b"2")],root="/prefix")
            events,seen=await self.drive(mw,underreported,chunks)
            self.assertEqual(seen,chunks[:2])
            self.assertEqual(passed,chunks[:1])
            self.assertEqual(closed,["partial spool"])
            self.assertEqual([events[0]["status"],len(events)],[413,2])
            self.assertIn("大小限制",events[1]["body"].decode())
            passed.clear()
            chunks=[request(b"123",True),request(b"45",True),request()]
            events,seen=await self.drive(mw,scope(),chunks)
            self.assertEqual((events[0]["status"],seen,passed),(200,chunks,chunks))

    async def test_uncaught_overflow_and_no_second_started_response(self):
        ran=[]
        async def app(location,receive,send):
            if location["query_string"]:
                await send({"type":"http.response.start","status":200})
            await receive()
            ran.append("never")
        with patch.object(gate,"_UPLOAD_BYTES",5):
            mw=gate.UploadBodyAdmission(app)
            events,_=await self.drive(mw,scope(),[request(b"123456")])
            self.assertEqual(events[0]["status"],413)
            emitted=[]
            async def receive():
                return request(b"123456")
            async def send(event):
                emitted.append(event)
            started=scope()
            started["query_string"]=b"start=early"
            with self.assertRaises(ValueError):
                await mw(started,receive,send)
            self.assertEqual([x["status"] for x in emitted],[200])
            self.assertEqual(ran,[])

    def test_all_actual_multipart_routes_are_protected_and_cors_wraps_gate(self):
        root=Path(__file__).resolve().parents[1]/"src"/"autobookforge"/"api"
        route_tree=ast.parse((root/"routes.py").read_text(encoding="utf-8"))
        found=[]
        for fn in ast.walk(route_tree):
            if not isinstance(fn,(ast.FunctionDef,ast.AsyncFunctionDef)):
                continue
            if not any(isinstance(x,ast.Call) and getattr(x.func,"id",None)=="File" for x in fn.args.defaults):
                continue
            for node in fn.decorator_list:
                if isinstance(node,ast.Call) and getattr(node.func,"attr",None)=="post":
                    path="/api"+node.args[0].value.replace("{job_id}","test-id")
                    found.append(path)
                    self.assertIsNotNone(gate.request_body_limit(scope(path)))
        self.assertEqual(len(found),13)
        self.assertLess(gate.request_body_limit(scope("/api/jobs/id/artifact-review-response")),
                        gate.request_body_limit(scope("/api/jobs/id/artifact-compare")))
        main=ast.parse((root/"main.py").read_text(encoding="utf-8"))
        middleware=[node.value for node in main.body if isinstance(node,ast.Expr)
                    and isinstance(node.value,ast.Call) and getattr(node.value.func,"attr",None)=="add_middleware"]
        self.assertEqual([expr.args[0].id for expr in middleware[:2]],["UploadBodyAdmission","CORSMiddleware"])
        self.assertEqual(middleware[0].keywords[0].value.id,"MultiPartException")


@unittest.skipUnless(importlib.util.find_spec("fastapi") is not None and
                     (importlib.util.find_spec("multipart") is not None or importlib.util.find_spec("python_multipart") is not None),
                     "FastAPI multipart runtime is not installed")
class InstalledMultipartTest(unittest.IsolatedAsyncioTestCase):
    drive = AdmissionTest.drive

    async def test_main_gate_does_not_forward_large_multipart_and_closes_partial_spool(self):
        from tempfile import SpooledTemporaryFile
        from autobookforge.api.main import app
        items=[]
        def bind(*args,**kwargs):
            file=SpooledTemporaryFile(*args,**kwargs)
            items.append(file)
            return file
        first=b'--test\r\nContent-Disposition: form-data; name="file"; filename="proof.txt"\r\n\r\nshort'
        second=b"x"*256+b"\r\n--test--\r\n"
        location=scope(headers=[(b"content-type",b"multipart/form-data; boundary=test")])
        with patch.object(gate,"_UPLOAD_BYTES",len(first)+4),patch("starlette.formparsers.SpooledTemporaryFile",bind):
            events,received=await self.drive(app,location,[request(first,True),request(second)])
        self.assertEqual(events[0]["status"],413)
        self.assertEqual(len(events),2)
        self.assertEqual(len(received),2)
        self.assertTrue(items and all(file.closed for file in items))
