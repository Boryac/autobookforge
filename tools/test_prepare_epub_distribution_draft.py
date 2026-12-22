from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

from prepare_epub_distribution_draft import create_draft, preview
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class OfflineDistributionDraftTest(TestCase):
    def test_exact_declared_isbn_and_canonical_price_produce_only_a_fresh_draft(self):
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            source=root/'book.epub'
            manifest=root/'draft-fields.json'
            destination=root/'draft.json'
            build_epub(BookSplit('Internal title',[Chapter(0,'Internal chapter','Private prose.')]),str(source),
                       author='Private author',publisher='Internal publisher',identifier='urn:isbn:9780306406157')
            payload=source.read_bytes()
            digest=sha256(payload).hexdigest()
            declaration={"schema":"autobookforge.epub-distribution-declaration.v1","public_title":"Public title",
                         "publisher_label":"Publisher named by author","channel_label":"Local bookstore pilot",
                         "expected_isbn13":"978-0-306-40615-7","price":{"currency":"CNY","amount":"19.90"}}
            def set_manifest(values):
                manifest.write_text(json.dumps(values),encoding='utf-8')
            set_manifest(declaration)
            plan=preview(source,manifest,digest)
            self.assertEqual(plan['distribution_status'],'draft_not_submitted')
            self.assertEqual(plan['isbn13'],'9780306406157')
            self.assertFalse(destination.exists())
            for bad in (
                dict(declaration,expected_isbn13='9780140328721'),
                dict(declaration,price={"currency":"CNY","amount":"1e2"}),
                dict(declaration,price={"currency":"JPY","amount":"19.90"}),
                dict(declaration,price={"currency":"CNY","amount":19.9}),
                dict(declaration,status='published'),
            ):
                set_manifest(bad)
                with self.assertRaises(ValueError):
                    preview(source,manifest,digest)
            set_manifest(dict(declaration,price={"currency":"CNY","amount":"20.00"}))
            with self.assertRaises(ValueError):
                create_draft(source,manifest,digest,plan['accept'],destination)
            self.assertFalse(destination.exists())
            set_manifest(declaration)
            result=create_draft(source,manifest,digest,plan['accept'],destination)
            raw=destination.read_bytes()
            draft=json.loads(raw)
            self.assertEqual(draft['price'],{'currency':'CNY','amount':'19.90'})
            self.assertEqual(result['state'],'wrote_local_draft')
            for hidden in (b'book.epub',b'Internal title',b'Private prose',b'Private author',b'Internal publisher'):
                self.assertNotIn(hidden,raw)
            with self.assertRaises(FileExistsError):
                create_draft(source,manifest,digest,plan['accept'],destination)
            self.assertEqual(destination.read_bytes(),raw)
            self.assertEqual(source.read_bytes(),payload)
            ambiguous=root/'ambiguous.epub'
            with ZipFile(source) as old,ZipFile(ambiguous,'w') as new:
                for item in old.infolist():
                    data=old.read(item)
                    if item.filename.endswith('.opf'):
                        data=data.replace(b'</metadata>',b'<dc:identifier>urn:isbn:9780140328721</dc:identifier></metadata>')
                    new.writestr(item,data)
            with self.assertRaises(ValueError):
                preview(ambiguous,manifest,sha256(ambiguous.read_bytes()).hexdigest())
