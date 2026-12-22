import ast
import asyncio
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

from autobookforge.api.artifact_public_sample import (
    PUBLIC_SAMPLE_REQUEST_LIMIT, decode_public_sample_request, process_public_sample,
)
from autobookforge.api.artifact_spine import ArtifactSpineError, inspect_epub_spine
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class SampleEndpointTest(TestCase):
    def setUp(self):
        td=TemporaryDirectory()
        self.addCleanup(td.cleanup)
        self.root=Path(td.name)
        self.epub=self.root/"source.epub"
        self.rows=[
            {"title":"First selected heading","paragraphs":["First selected line.","Second selected line."]},
            {"title":"Other selected heading","paragraphs":["Third selected line."]},
        ]
        build_epub(BookSplit("Hidden original title",[
            Chapter(i,row["title"],"\n\n".join(row["paragraphs"]+["Private remainder."]))
            for i,row in enumerate(self.rows)
        ]),str(self.epub),author="Hidden author")
        self.raw=self.epub.read_bytes()
        self.pin=sha256(self.raw).hexdigest()
        spine=inspect_epub_spine(self.raw,self.pin)["spine"]
        for row in self.rows:
            row["ordinal"]=next(item["ordinal"] for item in spine if item["title"]==row["title"])
        self.data={"sha256":self.pin,"chapters":[{
            "ordinal":row["ordinal"],"title_sha256":sha256(row["title"].encode()).hexdigest(),
            "paragraph_sha256":[sha256(line.encode()).hexdigest() for line in row["paragraphs"]],
        } for row in self.rows],"public":{"schema":"autobookforge.epub-public-sample.v1",
            "title":"Public title","author":"Public author","language":"en","notice":"Selected public excerpt.",
            "presentation":{"style":"editorial","sample_label":"Trial sample"},
            "cta":{"label":"Official information","url":"https://example.org/book"}}}

    def call(self,data=None):
        request=decode_public_sample_request(json.dumps(self.data if data is None else data).encode())
        return process_public_sample(self.raw,self.pin,request)

    def test_actual_web_endpoint_build_matches_same_legacy_plan_pin_and_public_only_members(self):
        from prepare_public_sample_epub import preview

        selection,public=self.root/"selection.json",self.root/"public.json"
        selection.write_text(json.dumps({"schema":"autobookforge.epub-public-excerpt-selection.v1",
                                         "chapters":self.rows}),encoding="utf-8")
        public.write_text(json.dumps(self.data["public"]),encoding="utf-8")
        expected=preview(self.epub,selection,public,self.pin)
        route=self.endpoint()
        report=asyncio.run(route("job",self.request(json.dumps(self.data).encode())))
        self.assertEqual(report["accept"],expected["accept"])
        self.assertEqual((report["chapters"],report["paragraphs"]),(2,3))
        for excluded in ("Public title","First selected heading","First selected line","Private", "payload"):
            self.assertNotIn(excluded,str(report))
        approved={**self.data,"accept":report["accept"],"consent":True}
        binary=asyncio.run(route("job",self.request(json.dumps(approved).encode())))
        output=binary["content"]
        self.assertEqual(binary["media_type"],"application/epub+zip")
        self.assertEqual(binary["headers"]["X-ABF-Output-SHA256"],sha256(output).hexdigest())
        self.assertEqual(binary["headers"]["X-ABF-Sample-Plan"],report["accept"])
        with ZipFile(BytesIO(output)) as archive:
            names=archive.namelist()
            self.assertTrue(any(name.endswith("styles/sample.css") for name in names))
            combined=b"".join(archive.read(name) for name in names)
            for included in (b"Public title",b"Public author",b"First selected line.",b"Other selected heading",
                             b"Trial sample",b"https://example.org/book"):
                self.assertIn(included,combined)
            for excluded in (b"Hidden original title",b"Hidden author",b"Private remainder.",self.pin.encode()):
                self.assertNotIn(excluded,combined)
        self.assertEqual(self.epub.read_bytes(),self.raw)
        self.assertEqual(set(self.root.iterdir()),{self.epub,selection,public})

    def test_stale_acceptance_order_unapproved_or_invalid_public_inputs_fail(self):
        self.assertRaises(ValueError,self.call,{**self.data,"accept":"0"*64})
        initial=self.call()
        self.assertRaises(ArtifactSpineError,self.call,{
            **self.data,"accept":initial["accept"],"consent":True,
            "public":{**self.data["public"],"author":"Another public authority"},
        })
        with self.assertRaises(ArtifactSpineError):
            process_public_sample(self.raw,"0"*64,decode_public_sample_request(json.dumps(self.data).encode()))
        self.data["chapters"][0]["paragraph_sha256"].reverse()
        self.assertRaises(ArtifactSpineError,self.call)
        self.data["public"]["cta"]["url"] = "https://example.org/book?secret=1"
        self.assertRaises(ValueError,self.call)

    def test_malformed_generated_bytes_become_safe_artifact_conflict(self):
        from unittest.mock import patch

        approved={**self.data,"accept":self.call()["accept"],"consent":True}
        with patch("autobookforge.api.artifact_public_sample.build_public_sample",
                   side_effect=lambda target,*_:target.write(b"malformed private internal bytes")):
            with self.assertRaisesRegex(ArtifactSpineError,"^Generated public sample failed exact verification[.]$"):
                self.call(approved)

    def test_route_caps_stream_and_refuses_wrong_content_type_before_source_read(self):
        def never_read(*args):
            self.fail("Invalid sample request must not read a source.")
        route=self.endpoint(never_read)
        with self.assertRaisesRegex(ValueError,"413"):
            asyncio.run(route("job",self.request(b" "*PUBLIC_SAMPLE_REQUEST_LIMIT,b"x")))
        with self.assertRaisesRegex(ValueError,"415"):
            asyncio.run(route("job",self.request(b"{}",content_type="text/plain")))

    def request(self,*parts,content_type="application/json"):
        class Request:
            headers={"content-type":content_type}
            async def stream(self):
                for part in parts:
                    yield part
        return Request()

    def endpoint(self,handler=None):
        route=Path(__file__).resolve().parents[1]/"src/autobookforge/api/routes.py"
        fn=next(node for node in ast.parse(route.read_text("utf-8")).body
                if isinstance(node,ast.AsyncFunctionDef) and node.name=="post_epub_public_sample")
        fn.decorator_list=[]
        def view(job,pin,observe):
            self.assertEqual((job,pin),("job",self.pin))
            return dict(observe(self.raw,pin),job_id=job)
        async def run(call,*args):
            return call(*args)
        scope={"Request":object, "PUBLIC_SAMPLE_REQUEST_LIMIT":PUBLIC_SAMPLE_REQUEST_LIMIT,
               "decode_public_sample_request":decode_public_sample_request,"process_public_sample":process_public_sample,
               "HTTPException":lambda status_code,detail:ValueError(str(status_code)),
               "run_in_threadpool":run, "_read_current_epub_view":handler or view,
               "Response":lambda content,**kwargs:dict(content=content,**kwargs)}
        exec(compile(ast.Module(body=[fn],type_ignores=[]),str(route),"exec"),scope)
        return scope["post_epub_public_sample"]
