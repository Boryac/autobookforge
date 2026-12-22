from hashlib import sha256
from io import BytesIO
from pathlib import Path
import re
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

from autobookforge.api.artifact_delivery import preflight_epub_delivery
from autobookforge.api.artifact_spine import ArtifactSpineError
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class DeliveryPreflightTest(TestCase):
    def test_exact_archive_combines_scopes_and_holds_ambiguous_metadata(self):
        expected='9780306406157'
        with TemporaryDirectory() as scratch:
            epub=Path(scratch,'book.epub')
            build_epub(BookSplit('Private fixture',[Chapter(0,'Chapter','Unshared sample prose.')]),
                       str(epub),identifier='urn:isbn:'+expected)
            raw=epub.read_bytes()
        digest=sha256(raw).hexdigest()
        skip=preflight_epub_delivery(raw,digest)
        self.assertEqual(skip['state'],'pass')
        self.assertEqual(skip['receipt'],{'state':'pass'})
        self.assertEqual(skip['isbn'],{'state':'skipped'})
        self.assertEqual(preflight_epub_delivery(raw,digest,expected)['isbn']['state'],'match')
        with self.assertRaises(ValueError):
            preflight_epub_delivery(raw,digest,expected+' 9780140328721')
        with self.assertRaises(ArtifactSpineError):
            preflight_epub_delivery(raw,'0'*64)
        changed=BytesIO()
        with ZipFile(BytesIO(raw)) as source,ZipFile(changed,'w') as out:
            for item in source.infolist():
                data=source.read(item)
                if item.filename.endswith('.opf'):
                    data=re.sub(rb'<dc:language>[^<]+</dc:language>',b'<dc:language>bad_lang!</dc:language>',data,count=1)
                    data=data.replace(b'</metadata>',b'<dc:identifier>urn:isbn:9780140328721</dc:identifier></metadata>')
                out.writestr(item,data)
        second=changed.getvalue()
        hold=preflight_epub_delivery(second,sha256(second).hexdigest(),expected)
        self.assertEqual(hold['state'],'hold')
        self.assertEqual(hold['channel']['state'],'pass')
        self.assertEqual(hold['accessibility'],{'state':'hold','findings':1,'not_checked':0})
        self.assertEqual(hold['isbn']['state'],'ambiguous')
        self.assertNotIn('9780140328721',str(hold))
        self.assertNotIn('Unshared',str(hold))
