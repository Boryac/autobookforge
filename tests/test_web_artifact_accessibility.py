from hashlib import sha256
from io import BytesIO
from pathlib import Path
import re
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

from autobookforge.api.artifact_accessibility import advise_epub_accessibility
from autobookforge.api.artifact_spine import ArtifactSpineError
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.scholarly_note import ScholarlyNote
from autobookforge.core.reference_table import ReferenceTable
from autobookforge.core.splitter import BookSplit, Chapter


class WebAccessibilityAdvisoryTest(TestCase):
    def test_real_epub_valid_and_known_advisory_hold(self):
        with TemporaryDirectory() as scratch:
            epub = Path(scratch,'book.epub')
            build_epub(BookSplit('Private sample',[Chapter(0,'Opening','Synthetic secret prose.')]),str(epub),
                       scholarly_note=ScholarlyNote(0,'Synthetic secret prose.','1','Private note.'))
            raw=epub.read_bytes()
        def inspect(data):
            result=advise_epub_accessibility(data,sha256(data).hexdigest())
            return result,{rule['id']:rule for rule in result['checks']}
        baseline,initial=inspect(raw)
        self.assertEqual(baseline['state'],'pass')
        self.assertGreater(initial['local_fragment_targets']['examined'],0)
        self.assertNotIn('Private',str(baseline))
        changed=BytesIO()
        with ZipFile(BytesIO(raw)) as src, ZipFile(changed,'w') as dst:
            for name in src.namelist():
                data=src.read(name)
                if name.endswith('.opf'):
                    data=re.sub(rb'<dc:language>[^<]+</dc:language>',b'<dc:language>bad_lang!</dc:language>',data,count=1)
                if name.endswith('chap_0000.xhtml'):
                    extra=(b'<h1>Known H1</h1><h4>Known heading jump</h4>'
                           b'<img alt="" /><img role="presentation" />'
                           b'<a href="#missing-secret">Local broken link</a>'
                           b'<a href="#percent%20escaped">Outside checked syntax</a>'
                           b'<a href="https://example.invalid/path#external">External out of scope</a>')
                    data=data.replace(b'</body>',extra+b'</body>')
                dst.writestr(name,data)
        amended,rules=inspect(changed.getvalue())
        self.assertEqual(amended['state'],'hold')
        self.assertEqual([v['findings'] for v in rules.values()],[1,1,1,1,0,0])
        self.assertEqual(rules['local_fragment_targets']['not_checked'],1)
        self.assertNotIn('missing-secret',str(amended))
        self.assertNotIn('example.invalid',str(amended))
        with self.assertRaises(ArtifactSpineError):
            advise_epub_accessibility(changed.getvalue(),sha256(raw).hexdigest())


    def test_actual_authored_table_and_static_link_labels(self):
        with TemporaryDirectory() as scratch:
            epub=Path(scratch,'table.epub')
            title = 'Reference caption'
            table = ReferenceTable(0,title,("Event","Note"),(("Opening","Example"),))
            build_epub(BookSplit('Fixture',[Chapter(0,'Table chapter',
                "Reference caption\nEvent | Note\nOpening | Example")]),str(epub),reference_table=table)
            raw=epub.read_bytes()
        def inspect(data):
            result=advise_epub_accessibility(data,sha256(data).hexdigest())
            return result,{rule['id']:rule for rule in result['checks']}
        baseline, initial=inspect(raw)
        self.assertEqual(baseline['state'],'pass')
        self.assertEqual(initial['semantic_table_structure']['examined'],1)
        changed=BytesIO()
        with ZipFile(BytesIO(raw)) as src,ZipFile(changed,'w') as dst:
            for name in src.namelist():
                data=src.read(name)
                if name.endswith('chap_0000.xhtml'):
                    data=re.sub(rb'<caption>.*?</caption>',b'',data,count=1,flags=re.S)
                    data=re.sub(rb'<th(?: [^>]*)?>',b'<td>',data).replace(b'</th>',b'</td>')
                    extra=(b'<a href="https://example.invalid/blank"></a>'
                           b'<a href="https://example.invalid/text"><span>Named link</span></a>'
                           b'<a href="https://example.invalid/aria" aria-label="Named"></a>'
                           b'<a href="https://example.invalid/image"><img alt="Named image"/></a>'
                           b'<a href="https://example.invalid/aria-reference" aria-labelledby="missing"></a>'
                           b'<table><tr><td>Ambiguous use</td></tr></table>'
                           b'<table role="presentation"><tr><td>Explicitly decorative</td></tr></table>')
                    data=data.replace(b'</body>',extra+b'</body>')
                dst.writestr(name,data)
        report,rules=inspect(changed.getvalue())
        self.assertEqual(report['state'],'hold')
        self.assertEqual([(rules[id]['examined'],rules[id]['findings'],rules[id]['not_checked']) for id in (
            'actionable_link_label','semantic_table_structure'
        )],[(initial['actionable_link_label']['examined']+4,1,1),(1,1,1)])
        self.assertNotIn('example.invalid',str(report))
        self.assertNotIn('Named link',str(report))
