from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

from PIL import Image

from prepare_epub_review_excerpt import package_review, preview
from autobookforge.api.artifact_spine import inspect_epub_spine
from autobookforge.core.chapter_figure import InlineFigureSpec
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class ReviewExcerptTest(TestCase):
    def test_real_archive_emits_only_the_approved_plain_paragraph(self):
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            book=root/'book.epub'
            selection=root/'selection.json'
            output=root/'review.zip'
            exact='Public & <literal> paragraph.'
            figure=BytesIO()
            Image.new('RGB',(32,32),(128,140,160)).save(figure,format='PNG')
            png=figure.getvalue()
            build_epub(BookSplit('Private book title',[Chapter(0,'Public choice',exact+'\nUnselected secret same chapter.'),
                           Chapter(1,'Secret other chapter','Unselected secret other chapter.'),
                           Chapter(2,'Second public choice','Second public excerpt.')]),str(book),
                       inline_figure=InlineFigureSpec(0,exact,png,sha256(png).hexdigest(),'Private alt','Private caption'))
            payload=book.read_bytes()
            digest=sha256(payload).hexdigest()
            index=inspect_epub_spine(payload,digest)['spine']
            n=next(row['ordinal'] for row in index if row['title']=='Public choice')
            chosen={"schema":"autobookforge.epub-public-excerpt-selection.v1",
                    "chapters":[{"ordinal":n,"title":"Public choice","paragraphs":[exact]}]}
            selection.write_text(json.dumps(chosen),encoding='utf-8')
            plan=preview(book,selection,digest)
            self.assertFalse(output.exists())
            with self.assertRaises(ValueError):
                package_review(book,selection,digest,'0'*64,output)
            self.assertFalse(output.exists())
            done=package_review(book,selection,digest,plan['accept'],output)
            with ZipFile(output) as delivered:
                self.assertEqual(delivered.namelist(),['review.html','manifest.json'])
                html=delivered.read('review.html')
                manifest=json.loads(delivered.read('manifest.json'))
            self.assertIn(b'Public &amp; &lt;literal&gt; paragraph.',html)
            combined=html+json.dumps(manifest).encode()
            for banned in (b'Private book title',b'Private alt',b'Private caption',b'Secret other',b'Unselected',b'<img',b'.xhtml'):
                self.assertNotIn(banned,combined)
            with ZipFile(book) as zip_book:
                expected_member=sha256(zip_book.read('EPUB/chap_0000.xhtml')).hexdigest()
            self.assertEqual(manifest['selected'][0]['chapter_member_sha256'],expected_member)
            self.assertEqual(manifest['review_html_sha256'],sha256(html).hexdigest())
            self.assertEqual(done['state'],'packaged')
            self.assertEqual(book.read_bytes(),payload)
            kept=output.read_bytes()
            with self.assertRaises(FileExistsError):
                package_review(book,selection,digest,plan['accept'],output)
            self.assertEqual(output.read_bytes(),kept)
            n2=next(row['ordinal'] for row in index if row['title']=='Second public choice')
            chosen["chapters"].append({"ordinal":n2,"title":"Second public choice","paragraphs":["Second public excerpt."]})
            selection.write_text(json.dumps(chosen),encoding='utf-8')
            second=root/'two-selected.zip'
            with self.assertRaises(ValueError):
                package_review(book,selection,digest,plan['accept'],second)
            self.assertFalse(second.exists())
            new_plan=preview(book,selection,digest)
            package_review(book,selection,digest,new_plan['accept'],second)
            with ZipFile(second) as approved:
                two=approved.read('review.html')
            self.assertLess(two.index(b'Public &amp;'),two.index(b'Second public excerpt.'))
            self.assertNotIn(b'Unselected secret',two)

    def test_duplicate_rich_hidden_and_stale_choices_refuse(self):
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            source=root/'book.epub'
            select=root/'selection.json'
            build_epub(BookSplit('Synthetic source',[Chapter(0,'Choice','Exact public paragraph.')]),str(source))
            original=source.read_bytes()
            digest=sha256(original).hexdigest()
            ordinal=next(row['ordinal'] for row in inspect_epub_spine(original,digest)['spine'] if row['title']=='Choice')
            select.write_text(json.dumps({"schema":"autobookforge.epub-public-excerpt-selection.v1",
                "chapters":[{"ordinal":ordinal,"title":"Choice","paragraphs":["Exact public paragraph."]}]}),encoding='utf-8')
            approved=preview(source,select,digest)
            for i,markup in enumerate((b'<p>Exact public paragraph.</p><p>Exact public paragraph.</p>',
                                       b'<p><em>Exact public paragraph.</em></p>',
                                       b'<p hidden="hidden">Exact public paragraph.</p>')):
                changed=root/('variant-'+str(i)+'.epub')
                with ZipFile(source) as previous,ZipFile(changed,'w') as out:
                    for item in previous.infolist():
                        data=previous.read(item)
                        if item.filename.endswith("chap_0000.xhtml"):
                            data=data.replace(b'<p>Exact public paragraph.</p>',markup)
                        out.writestr(item,data)
                new_digest=sha256(changed.read_bytes()).hexdigest()
                with self.assertRaises(ValueError):
                    preview(changed,select,new_digest)
                with self.assertRaises(ValueError):
                    package_review(changed,select,digest,approved['accept'],root/'unused.zip')
            self.assertFalse((root/'unused.zip').exists())
