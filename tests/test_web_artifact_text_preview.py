from hashlib import sha256
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

from autobookforge.api.artifact_spine import ArtifactSpineError, inspect_epub_spine
from autobookforge.api.artifact_text_preview import epub_text_preview
from autobookforge.core.authored_verse import AuthoredVerse
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.scholarly_note import ScholarlyNote
from autobookforge.core.splitter import BookSplit, Chapter


class ArtifactPreviewTest(TestCase):
    def setUp(self):
        verse = ("First poetic line.", "Second poetic line.")
        anchor = "Annotated prose."
        book = BookSplit("Preview proof", [Chapter(0,"Verse chapter","\n".join((*verse,anchor)))])
        with TemporaryDirectory() as scratch:
            epub = Path(scratch, "sample.epub")
            build_epub(book, str(epub), authored_verse=AuthoredVerse(0,(verse,)), scholarly_note=ScholarlyNote(
                0,anchor,"1","The actual note."))
            self.payload = epub.read_bytes()
        digest = sha256(self.payload).hexdigest()
        rows = inspect_epub_spine(self.payload,digest)["spine"]
        self.ordinal = next(row["ordinal"] for row in rows if row["title"]=="Verse chapter")

    def test_actual_heading_verse_and_note_remain_without_hrefs_or_styles(self):
        actual = epub_text_preview(self.payload,sha256(self.payload).hexdigest(),self.ordinal)
        html = actual["html"]
        self.assertRegex(html,r"<h[1-6]>Verse chapter</h[1-6]>")
        self.assertLess(html.index("First poetic line."), html.index("Second poetic line."))
        self.assertIn("<br>",html)
        self.assertIn("<aside>",html)
        self.assertIn("The actual note.",html)
        self.assertNotIn("href=",html)
        self.assertNotIn("class=",html)
        with self.assertRaises(ArtifactSpineError):
            epub_text_preview(self.payload,"0"*64,self.ordinal)

    def test_malicious_resources_stripped_and_malformed_xml_rejected(self):
        def rewrite(extra):
            dst = BytesIO()
            with ZipFile(BytesIO(self.payload)) as src, ZipFile(dst,"w") as out:
                for member in src.namelist():
                    data = src.read(member)
                    if member.endswith("chap_0000.xhtml"):
                        data = data.replace(b'</body>',extra+b'</body>')
                    out.writestr(member,data)
            return dst.getvalue()
        payload = rewrite(b'<script>SCRIPT_MUST_NOT_SHOW</script><img src="https://example.invalid/image" onerror="JS"/><iframe src="https://example.invalid/frame"/><form action="https://example.invalid/"><p>FORM_HIDDEN</p></form><a href="javascript:alert(0)">Visible &lt; literal</a><p onclick="JS" style="color:red">Kept prose</p>')
        clean = epub_text_preview(payload,sha256(payload).hexdigest(),self.ordinal)["html"]
        for banned in ('<script','<iframe','<img','<form','javascript:', 'https:', 'onclick','style=','SCRIPT_MUST_NOT_SHOW','FORM_HIDDEN'):
            self.assertNotIn(banned,clean)
        self.assertIn('Visible &lt; literal',clean)
        self.assertIn('<p>Kept prose</p>',clean)
        malformed = rewrite(b'<p><strong></p>')
        with self.assertRaises(ArtifactSpineError):
            epub_text_preview(malformed,sha256(malformed).hexdigest(),self.ordinal)
