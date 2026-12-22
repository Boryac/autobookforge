from hashlib import sha256
from io import BytesIO
from pathlib import Path
import re
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

from autobookforge.api.artifact_isbn import isbn13, review_epub_isbn
from autobookforge.api.artifact_spine import ArtifactSpineError
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class WebIsbnReviewTest(TestCase):
    def test_isbn13_rejects_checksummed_ismn_group_but_keeps_book_prefixes(self):
        self.assertEqual(isbn13('978-0-306-40615-7'), '9780306406157')
        self.assertEqual(isbn13('979-10-90636-07-1'), '9791090636071')
        # Valid mod-10 checksum; the 979-0 group belongs to ISMN, not ISBN.
        with self.assertRaises(ValueError):
            isbn13('979-0-060-11561-5')

    def test_real_package_explicit_declarations_only(self):
        known = '9780306406157'
        other = '9780140328721'
        with TemporaryDirectory() as scratch:
            book = BookSplit('Private fixture',[Chapter(0,'Chapter','Unrelated content.')])
            def make(identifier):
                target = Path(scratch,'book.epub')
                build_epub(book,str(target),identifier=identifier)
                return target.read_bytes()
            urn = make('urn:isbn:'+known)
            naked = make(known)
        self.assertEqual(isbn13('978-0-306-40615-7'),known)
        with self.assertRaises(ValueError):
            isbn13('9780306406158')
        def check(data, expected=known):
            return review_epub_isbn(data,sha256(data).hexdigest(),expected)
        self.assertEqual(check(urn)['state'],'match')
        self.assertEqual(check(naked)['state'],'missing')
        marked=BytesIO()
        with ZipFile(BytesIO(naked)) as src, ZipFile(marked,'w') as dst:
            for name in src.namelist():
                data=src.read(name)
                if name.endswith('.opf'):
                    data = re.sub(rb'(<dc:identifier[^>]*)(>)',
                                  rb'\1 xmlns:opf="http://www.idpf.org/2007/opf" opf:scheme="ISBN"\2',data,count=1)
                dst.writestr(name,data)
        self.assertEqual(check(marked.getvalue())['state'],'match')
        mismatch = check(urn,other)
        self.assertEqual(mismatch['state'],'mismatch')
        self.assertNotIn(known,str(mismatch))
        with self.assertRaises(ArtifactSpineError):
            review_epub_isbn(urn,'0'*64,known)
        out=BytesIO()
        with ZipFile(BytesIO(urn)) as src, ZipFile(out,'w') as dst:
            for name in src.namelist():
                data=src.read(name)
                if name.endswith('.opf'):
                    added = (f'<dc:identifier id="second">{other}</dc:identifier>'
                             '<meta property="identifier-type" scheme="onix:codelist5" refines="#second">15</meta>')
                    data=data.replace(b'</metadata>',added.encode()+b'</metadata>')
                dst.writestr(name,data)
        self.assertEqual(check(out.getvalue())['state'],'ambiguous')
