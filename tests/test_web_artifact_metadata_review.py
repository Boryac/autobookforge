import ast
from hashlib import sha256
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

from autobookforge.api.artifact_metadata_review import expected_metadata_pins, review_epub_metadata
from autobookforge.api.artifact_spine import ArtifactSpineError
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


def pin(value):
    return sha256(value.encode("utf-8")).hexdigest()


class WebMetadataReviewTest(TestCase):
    def setUp(self):
        with TemporaryDirectory() as scratch:
            path=Path(scratch,"book.epub")
            build_epub(BookSplit("Exact Title",[Chapter(0,"Part One","Private test body.")]),str(path),
                       author="Original Author",publisher="A Publishing Desk")
            self.source=path.read_bytes()
        self.content=self.change()
        self.digest=sha256(self.content).hexdigest()

    def change(self,extra=b'<dc:rights> Rights Statement </dc:rights>',bad_chapter=False):
        buffer=BytesIO()
        with ZipFile(BytesIO(self.source)) as source, ZipFile(buffer,"w") as target:
            for name in source.namelist():
                data=source.read(name)
                if name.endswith(".opf"):
                    self.assertEqual(data.count(b"</metadata>"),1)
                    data=data.replace(b"</metadata>",extra+b"</metadata>")
                if bad_chapter and name.endswith("chap_0000.xhtml"):
                    data=b"<bad"
                target.writestr(name,data)
        return buffer.getvalue()

    def test_real_endpoint_returns_only_selected_field_states_for_exact_epub(self):
        route=self.route()
        result=route("job",self.digest,title_sha256=pin("Exact Title"),creator_sha256=pin("Original Author"),
                     publisher_sha256=pin("A Publishing Desk"),rights_sha256=pin("Rights Statement"))
        self.assertEqual(result,{"job_id":"job","schema":"autobookforge.epub-metadata-review.v1",
            "sha256":self.digest,"bytes":len(self.content),"state":"hold","publication_approved":False,
            "checks":[{"field":"title","state":"match"},{"field":"creator","state":"match"},
            {"field":"publisher","state":"match"},{"field":"rights","state":"mismatch"}]})
        result=route("job",self.digest,rights_sha256=pin(" Rights Statement "))
        self.assertEqual(result["checks"],[{"field":"rights","state":"match"}])
        self.assertNotIn("Original",str(result))
        self.assertNotIn("Rights Statement",str(result))
        self.assertNotIn(pin(" Rights Statement "),str(result))

    def test_no_casefold_or_lossy_dedup_and_flat_singleton_only(self):
        cases = [
            (self.content,{"title":pin("exact title")},"mismatch"),
            (self.change(b"<dc:title>Exact Title</dc:title>"),{"title":pin("Exact Title")},"ambiguous"),
            (self.change(b"<dc:rights><dc:title>Rights</dc:title></dc:rights>"),{"rights":pin("Rights")},"unsupported"),
            (self.change(b""),{"rights":pin("Rights")},"missing"),
            (self.change(bad_chapter=True),{"creator":pin("Original Author")},"match"),
        ]
        for raw,expected,state in cases:
            with self.subTest(state=state):
                result=review_epub_metadata(raw,sha256(raw).hexdigest(),expected)
                self.assertEqual(result["checks"],[{"field":next(iter(expected)),"state":state}])
        self.assertRaises(ArtifactSpineError,review_epub_metadata,self.content,"0"*64,{"title":pin("Exact Title")})

    def test_invalid_or_absent_pins_fail_before_snapshot(self):
        def never(*args):
            self.fail("Invalid expectations must not open the artifact.")
        route=self.route(view=never)
        for fields in ({},{"title_sha256":"Raw text"},{"creator_sha256":"A"*64}):
            with self.assertRaisesRegex(ValueError,"400"):
                route("job",self.digest,**fields)

    def route(self,view=None):
        path=Path(__file__).resolve().parents[1]/"src/autobookforge/api/routes.py"
        definition=next(node for node in ast.parse(path.read_text("utf8")).body
                        if isinstance(node,ast.FunctionDef) and node.name=="get_epub_metadata_review")
        definition.decorator_list=[]
        def verified(job,digest,observe):
            self.assertEqual((job,digest),("job",self.digest))
            return dict(observe(self.content,digest),job_id=job)
        scope={"Form":lambda default:default,"expected_metadata_pins":expected_metadata_pins,
               "review_epub_metadata":review_epub_metadata,"_read_current_epub_view":view or verified,
               "HTTPException":lambda status_code,detail:ValueError(str(status_code))}
        exec(compile(ast.Module(body=[definition],type_ignores=[]),str(path),"exec"),scope)
        return scope["get_epub_metadata_review"]
