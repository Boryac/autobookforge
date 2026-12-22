from hashlib import sha256
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from warnings import catch_warnings, simplefilter
from zipfile import ZipFile

from autobookforge.api.artifact_receipt import ArtifactReceiptError, read_epub_snapshot
from autobookforge.api.artifact_spine import ArtifactSpineError, inspect_epub_spine
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class ArtifactSpineTest(TestCase):
    def setUp(self):
        with TemporaryDirectory() as scratch:
            epub = Path(scratch, "book.epub")
            build_epub(BookSplit("Index", [Chapter(0,"First title","Synthetic first paragraph."),
                                          Chapter(1,"Second title","Synthetic second paragraph.")]), str(epub))
            self.payload = epub.read_bytes()

    def inspect(self, payload=None):
        payload = self.payload if payload is None else payload
        return inspect_epub_spine(payload, sha256(payload).hexdigest())

    def change(self, mutate, add=None):
        target = BytesIO()
        with ZipFile(BytesIO(self.payload)) as src, ZipFile(target, "w") as dst:
            for name in src.namelist():
                dst.writestr(name, mutate(name, src.read(name)))
            if add:
                with catch_warnings():
                    simplefilter("ignore", UserWarning)
                    dst.writestr(*add)
        return target.getvalue()

    def test_actual_archive_returns_opaque_ordinals_and_titles_pinned_to_receipt(self):
        receipt = self.inspect()
        self.assertEqual(receipt["bytes"], len(self.payload))
        titles = [row["title"] for row in receipt["spine"]]
        self.assertIn("First title", titles)
        self.assertIn("Second title", titles)
        self.assertLess(titles.index("First title"), titles.index("Second title"))
        self.assertEqual([row["ordinal"] for row in receipt["spine"]], list(range(1,len(titles)+1)))
        assert all(set(row) == {"ordinal","title"} for row in receipt["spine"])
        with self.assertRaises(ArtifactSpineError):
            inspect_epub_spine(self.payload, "0"*64)

    def test_reject_duplicate_paths_expansion_external_refs_and_dtd(self):
        unchanged = lambda name, value: value
        for invalid in [
            self.change(unchanged, ("META-INF/container.xml", b"x")),
            self.change(unchanged, ("../outside.xhtml", b"x")),
            self.change(lambda n,b: b.replace(b'chap_0000.xhtml', b'https://example.invalid/') if n.endswith('.opf') else b),
            self.change(lambda n,b: b'<!DOCTYPE html SYSTEM "file:///outside">' + b if n.endswith('chap_0000.xhtml') else b),
            self.change(lambda n,b: b' ' * (513 * 1024) if n.endswith('chap_0000.xhtml') else b),
        ]:
            with self.assertRaises(ArtifactSpineError):
                self.inspect(invalid)

    def test_opened_snapshot_matches_only_current_receipt_and_is_immutable(self):
        with TemporaryDirectory() as scratch:
            artifact = Path(scratch, "book.epub")
            artifact.write_bytes(self.payload)
            digest = sha256(self.payload).hexdigest()
            snapshot = read_epub_snapshot(artifact, "job", digest)
            self.assertEqual(inspect_epub_spine(snapshot, digest), self.inspect())
            artifact.write_bytes(self.payload[:-1] + bytes([self.payload[-1] ^ 1]))
            with self.assertRaises(ArtifactReceiptError):
                read_epub_snapshot(artifact, "job", digest)
            self.assertEqual(inspect_epub_spine(snapshot, digest), self.inspect())
