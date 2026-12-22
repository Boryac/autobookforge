from hashlib import sha256
from html import escape
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from autobookforge.api.artifact_review_excerpt import make_epub_review_excerpt
from autobookforge.api.artifact_spine import ArtifactSpineError, inspect_epub_spine
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class WebParagraphReviewTest(unittest.TestCase):
    def test_actual_epub_only_exports_explicit_one_plain_paragraph(self):
        text="雨后文字 & <提示>。"
        with TemporaryDirectory() as scratch:
            file=Path(scratch)/"source.epub"
            build_epub(BookSplit("Private library metadata",[
                Chapter(0,"Private chapter label",text+"\nUnselected same chapter."),
                Chapter(1,"Unselected chapter title","Unselected other body."),
            ]),str(file))
            blob=file.read_bytes()
        digest=sha256(blob).hexdigest()
        ordinal=next(row["ordinal"] for row in inspect_epub_spine(blob,digest)["spine"]
                     if row["title"]=="Private chapter label")
        pin=sha256(text.encode()).hexdigest()
        report=make_epub_review_excerpt(blob,digest,ordinal,pin)
        self.assertEqual((report["paragraph_sha256"],report["ordinal"],report["bytes"]),(pin,ordinal,len(blob)))
        static=report["html"]
        self.assertIn("<p>"+escape(text)+"</p>",static)
        self.assertIn("default-src 'none'",static)
        for forbidden in ("Private","Unselected","<script","<img","<form"," href=","EPUB/"):
            self.assertNotIn(forbidden,static)
        self.assertRaises(ArtifactSpineError,make_epub_review_excerpt,blob,"0"*64,ordinal,pin)
        self.assertRaises(ArtifactSpineError,make_epub_review_excerpt,blob,digest,ordinal+1,pin)
        needle=("<p>"+escape(text)+"</p>").encode()
        for error,variant in (("duplicate",needle+needle),("rich",needle.replace(b"<p>",b"<p><em>").replace(b"</p>",b"</em></p>")),
                              ("hidden",needle.replace(b"<p>",b'<p hidden="hidden">'))):
            with self.subTest(error=error):
                buffer=BytesIO()
                with ZipFile(BytesIO(blob)) as source, ZipFile(buffer,"w") as changed:
                    for info in source.infolist():
                        data=source.read(info)
                        if info.filename.endswith("chap_0000.xhtml"):
                            self.assertIn(needle,data)
                            data=data.replace(needle,variant,1)
                        changed.writestr(info,data)
                data=buffer.getvalue()
                self.assertRaises(ArtifactSpineError,make_epub_review_excerpt,data,sha256(data).hexdigest(),ordinal,pin)

    def test_selection_receipts_are_content_free_and_build_actual_native_zip(self):
        import ast
        import re
        from prepare_epub_review_excerpt import package_review, preview
        from autobookforge.api.artifact_review_excerpt import make_epub_review_selection
        import json

        collected = []
        rows = [(0,"First private title","First selected text.","Second selected text."),
                (1,"Second private title","Third selected text.","Unselected prose.")]
        with TemporaryDirectory() as td:
            epub=Path(td,"edition.epub")
            build_epub(BookSplit("Private title",[Chapter(i,title,a+"\n\n"+b) for i,title,a,b in rows]),str(epub))
            raw=epub.read_bytes()
            pin=sha256(raw).hexdigest()
            route_file=Path(__file__).resolve().parents[1]/"src/autobookforge/api/routes.py"
            definition=next(node for node in ast.parse(route_file.read_text("utf-8")).body
                            if isinstance(node,ast.FunctionDef) and node.name=="get_epub_review_excerpt")
            definition.decorator_list=[]
            def view(job, digest, observe):
                self.assertEqual((job,digest),("job",pin))
                return dict(observe(raw,digest),job_id=job)
            scope={"re":re,"make_epub_review_excerpt":make_epub_review_excerpt,
                   "make_epub_review_selection":make_epub_review_selection,"_read_current_epub_view":view}
            exec(compile(ast.Module(body=[definition],type_ignores=[]),str(route_file),"exec"),scope)
            route=scope["get_epub_review_excerpt"]
            order={item["title"]:item["ordinal"] for item in inspect_epub_spine(raw,pin)["spine"]}
            for (i,title,a,b) in rows:
                picked = []
                for text in ([b,a] if i == 0 else [a]):
                    check=route("job",pin,order[title],sha256(text.encode()).hexdigest(),purpose="selection")
                    self.assertEqual(check["job_id"],"job")
                    self.assertEqual(check["schema"],"autobookforge.epub-review-selection-proof.v1")
                    self.assertEqual(check["title_sha256"],sha256(title.encode()).hexdigest())
                    self.assertNotIn(title,str(check))
                    self.assertNotIn(text,str(check))
                    self.assertNotIn("html",check)
                    picked.append((check["paragraph_ordinal"],text))
                collected.append({"ordinal":order[title],"title":title,"paragraphs":[p for _,p in sorted(picked)]})
            selection=Path(td,"selected.json")
            selection.write_text(json.dumps({"schema":"autobookforge.epub-public-excerpt-selection.v1",
                                             "chapters":collected}),encoding="utf-8")
            candidate=preview(epub,selection,pin)
            target=Path(td,"review.zip")
            package_review(epub,selection,pin,candidate["accept"],target)
            with ZipFile(target) as archive:
                markup=archive.read("review.html").decode()
                self.assertLess(markup.index(rows[0][2]),markup.index(rows[0][3]))
                self.assertIn(rows[1][2],markup)
                self.assertNotIn(rows[1][3],markup)
            self.assertEqual(epub.read_bytes(),raw)
