from hashlib import sha256
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

from prepare_epub_distribution_draft import create_draft, preview, verify_draft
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

    def test_existing_draft_verification_requires_independent_acceptance_and_exact_values(self):
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            source=root/'book.epub'
            declaration=root/'draft-fields.json'
            output=root/'draft.json'
            build_epub(BookSplit('Internal title',[Chapter(0,'Opening','Never expose this prose.')]),str(source),
                       identifier='urn:isbn:9780306406157')
            payload=source.read_bytes()
            digest=sha256(payload).hexdigest()
            fields={"schema":"autobookforge.epub-distribution-declaration.v1",
                    "public_title":"Synthetic title","publisher_label":"Local test publisher",
                    "channel_label":"Synthetic channel","expected_isbn13":"9780306406157",
                    "price":{"currency":"JPY","amount":"0"}}
            declaration.write_text(json.dumps(fields),encoding='utf-8')
            accept=preview(source,declaration,digest)['accept']
            create_draft(source,declaration,digest,accept,output)
            complete=output.read_bytes()
            actual=verify_draft(source,declaration,digest,accept,output)
            self.assertEqual(actual['state'],'verified_local_draft')
            self.assertEqual(actual['distribution_status'],'draft_not_submitted')
            self.assertEqual(output.read_bytes(),complete)
            edited=json.loads(complete)
            mutants=[
                dict(edited,price={"currency":"JPY","amount":"1"}),
                dict(edited,price={"currency":"CNY","amount":"0.00"}),
                dict(edited,price={"currency":"JPY","amount":False}),
                dict(edited,isbn13="9780140328721"),
                dict(edited,channel_label="Changed channel"),
                dict(edited,artifact_sha256="0"*64),
                dict(edited,artifact_bytes=True),
                dict(edited,accept="0"*64),
                dict(edited,distribution_status='published'),
            ]
            for item in [json.dumps(entry).encode() for entry in mutants]+[
                b'{"price":{} ,'+complete.lstrip()[1:],
                b'{"\\u0070rice":{} ,'+complete.lstrip()[1:],
            ]:
                output.write_bytes(item)
                with self.assertRaises(ValueError):
                    verify_draft(source,declaration,digest,accept,output)
                self.assertEqual(output.read_bytes(),item)
            output.write_bytes(complete)
            for pin, approval in ((digest,"0"*64),("0"*64,accept)):
                with self.assertRaises(ValueError):
                    verify_draft(source,declaration,pin,approval,output)
            changed=dict(fields,price={"currency":"JPY","amount":"1"})
            declaration.write_text(json.dumps(changed),encoding='utf-8')
            with self.assertRaises(ValueError):
                verify_draft(source,declaration,digest,preview(source,declaration,digest)['accept'],output)
            declaration.write_text(json.dumps(fields),encoding='utf-8')
            cli=Path(__file__).with_name('prepare_epub_distribution_draft.py')
            for approval,status in ((accept,0),("0"*64,1)):
                run=subprocess.run([sys.executable,'-B',str(cli),'verify',str(source),str(declaration),str(output),
                                    '--sha256',digest,'--accept',approval],capture_output=True,timeout=15)
                self.assertEqual(run.returncode,status,run.stderr)
                self.assertNotIn(b'Synthetic title',run.stdout)
                self.assertNotIn(b'Never expose this prose.',run.stdout)
            self.assertEqual(source.read_bytes(),payload)
            self.assertEqual(output.read_bytes(),complete)
