from hashlib import sha256
from io import BytesIO
from pathlib import Path
import re
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile
from xml.etree import ElementTree as ET

from autobookforge.api.artifact_accessibility import advise_epub_accessibility
from autobookforge.api.artifact_spine import ArtifactSpineError, inspect_epub_spine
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
                           b'<img hidden="hidden" alt="Private hidden alt" /><img alt="" /><img role="presentation" />'
                           b'<a href="#missing-secret">Local broken link</a>'
                           b'<a href="#percent%20escaped">Outside checked syntax</a>'
                           b'<a href="https://example.invalid/path#external">External out of scope</a>')
                    data=data.replace(b'</body>',extra+b'</body>')
                dst.writestr(name,data)
        amended,rules=inspect(changed.getvalue())
        self.assertEqual(amended['state'],'hold')
        self.assertEqual([v['findings'] for v in rules.values()],[1,1,1,1,0,0])
        self.assertEqual(rules['local_fragment_targets']['not_checked'],1)
        self.assertEqual(rules["package_primary_language"]["locations"],[{"scope":"package_metadata"}])
        exact_spine=inspect_epub_spine(changed.getvalue(),sha256(changed.getvalue()).hexdigest())["spine"]
        chapter=next(row["ordinal"] for row in exact_spine if row["title"]=="Opening")
        self.assertEqual(rules["meaningful_image_alt"]["locations"],
            [{"scope":"spine","tag":"img","spine_ordinal":chapter,"tag_ordinal":2}])
        self.assertEqual(rules["heading_level_steps"]["locations"],
            [{"scope":"spine","tag":"h4","spine_ordinal":chapter,"tag_ordinal":1}])
        with ZipFile(changed) as archive:
            doc=ET.fromstring(archive.read(next(x for x in archive.namelist() if x.endswith("chap_0000.xhtml"))))
            anchors=list(doc.iter("{http://www.w3.org/1999/xhtml}a"))
            source_position=next(i for i,a in enumerate(anchors,1) if a.get("href")=="#missing-secret")
        self.assertEqual(rules["local_fragment_targets"]["locations"],
            [{"scope":"spine","tag":"a","spine_ordinal":chapter,"tag_ordinal":source_position}])
        self.assertNotIn("Private hidden alt",str(amended))
        self.assertNotIn("Known heading jump",str(amended))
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
        self.assertEqual(rules["actionable_link_label"]["locations"][0]["tag"],"a")
        self.assertEqual(rules["semantic_table_structure"]["locations"][0]["tag"],"table")
        self.assertEqual(len(rules["semantic_table_structure"]["locations"]),1)
        self.assertNotIn('example.invalid',str(report))
        self.assertNotIn('Named link',str(report))


    def test_more_than_eight_known_failures_preserves_complete_count(self):
        with TemporaryDirectory() as scratch:
            path=Path(scratch,"many.epub")
            build_epub(BookSplit("Synthetic",[Chapter(0,"Opening","No prose in locator.")]),str(path))
            source=path.read_bytes()
        changed=BytesIO()
        with ZipFile(BytesIO(source)) as src,ZipFile(changed,"w") as dst:
            for name in src.namelist():
                data=src.read(name)
                if name.endswith("chap_0000.xhtml"):
                    data=data.replace(b"</body>",b'<img alt="" />'*12+b"</body>")
                dst.writestr(name,data)
        raw=changed.getvalue()
        result=advise_epub_accessibility(raw,sha256(raw).hexdigest())
        images=next(item for item in result["checks"] if item["id"]=="meaningful_image_alt")
        self.assertEqual((images["examined"],images["findings"],images["not_checked"]),(12,12,0))
        self.assertTrue(images["locations_truncated"])
        self.assertEqual([at["tag_ordinal"] for at in images["locations"]],list(range(1,9)))
        self.assertNotIn("No prose",str(result))
