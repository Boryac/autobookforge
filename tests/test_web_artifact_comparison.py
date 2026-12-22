from hashlib import sha256
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from unittest.mock import patch

from autobookforge.api.artifact_comparison import compare_uploaded_epub
from autobookforge.api.artifact_spine import ArtifactSpineError
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class ArtifactComparisonTest(TestCase):
    def test_generated_books_have_bounded_private_evidence(self):
        with TemporaryDirectory() as scratch:
            folder = Path(scratch)
            def epub(name, text):
                path = folder / name
                build_epub(BookSplit('Private fixture', [Chapter(0,'Private chapter',text)]), str(path))
                return path.read_bytes()
            prior = epub('prior.epub','Private earlier paragraph.')
            candidate = epub('candidate.epub','Private changed paragraph.')
            digest = sha256(candidate).hexdigest()
            same = compare_uploaded_epub(BytesIO(candidate), candidate, digest)
            self.assertEqual(same['state'],'matched_scope')
            changed = compare_uploaded_epub(BytesIO(prior), candidate, digest)
            self.assertEqual(changed['state'],'changed')
            self.assertEqual(changed['candidate_sha256'],digest)
            self.assertEqual(changed['baseline_sha256'],sha256(prior).hexdigest())
            self.assertEqual(changed['baseline_bytes'],len(prior))
            self.assertIn('body_text',[x['code'] for x in changed['findings']])
            self.assertNotIn('Private',str(changed))
            self.assertEqual(compare_uploaded_epub(BytesIO(b'broken'),candidate,digest)['state'],'unverifiable')
            with self.assertRaises(ArtifactSpineError):
                compare_uploaded_epub(BytesIO(prior),candidate,'0'*64)
            with patch('autobookforge.api.artifact_comparison.MAX_ARCHIVE',1), self.assertRaises(ArtifactSpineError):
                compare_uploaded_epub(BytesIO(prior),candidate,digest)
            self.assertEqual(sorted(p.name for p in folder.iterdir()),['candidate.epub','prior.epub'])
