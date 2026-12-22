from hashlib import sha256
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase

from autobookforge.api.artifact_comparison import view_epub_pair
from autobookforge.api.artifact_spine import ArtifactSpineError
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class PairPreviewTest(TestCase):
    def test_two_actual_epubs_require_both_exact_digests_and_independent_ordinals(self):
        with TemporaryDirectory() as scratch:
            def make(name, rows):
                target = Path(scratch,name+'.epub')
                build_epub(BookSplit(name,[Chapter(i,title,body) for i,(title,body) in enumerate(rows)]),str(target))
                return target.read_bytes()
            prior = make('Prior',[('Before','Old content.'),('Unrelated','Unrelated prior paragraph.')])
            current = make('Current',[('Other','Unrelated current paragraph.'),('After','New content.')])
            prior_sha = sha256(prior).hexdigest()
            current_sha = sha256(current).hexdigest()
            order = view_epub_pair(BytesIO(prior), current, prior_sha, current_sha)
            before = next(row['ordinal'] for row in order['prior']['spine'] if row['title']=='Before')
            after = next(row['ordinal'] for row in order['current']['spine'] if row['title']=='After')
            self.assertNotEqual(before,after)
            pair = view_epub_pair(BytesIO(prior),current,prior_sha,current_sha,ordinals=(before,after))
            self.assertEqual(pair['prior']['ordinal'],before)
            self.assertEqual(pair['current']['ordinal'],after)
            self.assertIn('Old content.',pair['prior']['html'])
            self.assertIn('New content.',pair['current']['html'])
            self.assertNotIn('Unrelated',pair['prior']['html']+pair['current']['html'])
            for old,new in (('0'*64,current_sha),(prior_sha,'0'*64)):
                with self.assertRaises(ArtifactSpineError):
                    view_epub_pair(BytesIO(prior),current,old,new,ordinals=(before,after))
            with self.assertRaises(ArtifactSpineError):
                view_epub_pair(BytesIO(prior),current,prior_sha,current_sha,ordinals=(before,256))
            self.assertEqual(sorted(p.name for p in Path(scratch).iterdir()),['Current.epub','Prior.epub'])
