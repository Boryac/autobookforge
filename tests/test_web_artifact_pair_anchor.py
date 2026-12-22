import ast
from hashlib import sha256
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
from unittest import TestCase
from zipfile import ZipFile

from autobookforge.api.artifact_pair_anchor import compare_pair_anchor, valid_pair_anchor
from autobookforge.api.artifact_spine import ArtifactSpineError, inspect_epub_spine
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


ANCHOR = "A uniquely shared editorial anchor."
PIN = sha256(ANCHOR.encode()).hexdigest()


class PairAnchorTest(TestCase):
    def setUp(self):
        self.old,self.old_ord=self.make("Old Chapter",["OLD start "+("x"*300),ANCHOR,"Prior follow."],second=True)
        self.new,self.new_ord=self.make("New Chapter",["New opening.","New neighbor.",ANCHOR,"New follow."])
        self.old_pin=sha256(self.old).hexdigest()
        self.new_pin=sha256(self.new).hexdigest()

    def make(self,title,paragraphs,second=False):
        with TemporaryDirectory() as tmp:
            path=Path(tmp,"book.epub")
            chapter=Chapter(int(second),title,"\n\n".join(paragraphs))
            build_epub(BookSplit("Fixture",[Chapter(0,"Excluded","Private excluded chapter."),chapter]
                if second else [chapter]),str(path))
            raw=path.read_bytes()
        selected=next(row["ordinal"] for row in inspect_epub_spine(raw,sha256(raw).hexdigest())["spine"]
                      if row["title"]==title)
        return raw,selected

    def route(self,old=None,new=None,old_pin=None,new_pin=None):
        old=self.old if old is None else old
        new=self.new if new is None else new
        old_pin=self.old_pin if old_pin is None else old_pin
        new_pin=self.new_pin if new_pin is None else new_pin
        route_file=Path(__file__).resolve().parents[1]/"src/autobookforge/api/routes.py"
        node=next(node for node in ast.parse(route_file.read_text("utf8")).body
                  if isinstance(node,ast.FunctionDef) and node.name=="get_epub_pair_anchor")
        node.decorator_list=[]
        def view(job,pin,inspect):
            self.assertEqual(job,"job")
            return dict(inspect(new,pin),job_id=job)
        env={"UploadFile":object,"File":lambda initial:initial,"Form":lambda initial:initial,
             "_validate_baseline_file":lambda item:self.assertEqual(item.filename,"old.epub"),
             "valid_pair_anchor":valid_pair_anchor,"compare_pair_anchor":compare_pair_anchor,
             "_read_current_epub_view":view}
        exec(compile(ast.Module(body=[node],type_ignores=[]),str(route_file),"exec"),env)
        return env["get_epub_pair_anchor"]("job",SimpleNamespace(filename="old.epub",file=BytesIO(old)),
                                          new_pin,old_pin,self.old_ord,self.new_ord,PIN)

    def test_matches_each_independent_ordinal_emits_only_bounded_adjacent_plain_context(self):
        result=self.route()
        self.assertEqual(result["schema"],"autobookforge.epub-pair-anchor.v1")
        self.assertEqual(result["job_id"],"job")
        self.assertEqual(result["paragraph_sha256"],PIN)
        self.assertFalse(result["visual_equivalence_verified"])
        self.assertNotEqual(self.old_ord,self.new_ord)
        self.assertEqual((result["prior"]["ordinal"],result["current"]["ordinal"]),(self.old_ord,self.new_ord))
        self.assertEqual(result["prior"]["before"],{"text":"x"*240,"truncated":True})
        self.assertEqual(result["prior"]["after"],{"text":"Prior follow.","truncated":False})
        self.assertEqual(result["current"]["before"],{"text":"New neighbor.","truncated":False})
        self.assertEqual(result["current"]["after"],{"text":"New follow.","truncated":False})
        for forbidden in (ANCHOR,"Private excluded","New opening.","Old Chapter","New Chapter"):
            self.assertNotIn(forbidden,str(result))

    def test_stale_or_ambiguous_source_never_returns_partial_context(self):
        self.assertRaises(ArtifactSpineError,self.route,old_pin="0"*64)
        self.assertRaises(ArtifactSpineError,self.route,new_pin="0"*64)
        for replacement in (
            b"<p>"+ANCHOR.encode()+b"</p><p>"+ANCHOR.encode()+b"</p>",
            b"<p><strong>"+ANCHOR.encode()+b"</strong></p>",
            b'<p hidden="hidden">'+ANCHOR.encode()+b"</p>",
            b"<p>Different anchor.</p>",
        ):
            with self.subTest(replacement=replacement):
                altered=BytesIO()
                with ZipFile(BytesIO(self.new)) as old, ZipFile(altered,"w") as new:
                    for name in old.namelist():
                        content=old.read(name)
                        if name.endswith("chap_0000.xhtml"):
                            literal=b"<p>"+ANCHOR.encode()+b"</p>"
                            self.assertIn(literal,content)
                            content=content.replace(literal,replacement,1)
                        new.writestr(name,content)
                data=altered.getvalue()
                self.assertRaises(ArtifactSpineError,self.route,new=data,new_pin=sha256(data).hexdigest())
