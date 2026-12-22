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
