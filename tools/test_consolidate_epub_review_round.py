from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest import TestCase
from unittest.mock import patch

from consolidate_epub_review_round import consolidate
from autobookforge.api.artifact_review import make_review_request, make_review_response
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class OfflineRoundConsolidationTest(TestCase):
    def test_real_round_reports_recommendations_and_holds_conflict_duplicates_and_stale(self):
        with TemporaryDirectory() as scratch:
            folder=Path(scratch)
            source=folder/'book.epub'
            build_epub(BookSplit('Private title',[Chapter(0,'Chapter','Private body.')]),str(source))
            original=source.read_bytes()
            digest=sha256(original).hexdigest()
            with patch('autobookforge.api.artifact_review.token_hex',side_effect=['1'*32,'2'*32]):
                request=json.dumps(make_review_request(original,digest)).encode()
                prior=json.dumps(make_review_request(original,digest)).encode()
            ask=folder/'request.json'
            ask.write_bytes(request)
            def reply(name,decisions,issues,round_data=request,indent=None):
                path=folder/name
                path.write_text(json.dumps(make_review_response(round_data,original,decisions,issues),indent=indent),
                                encoding='utf-8')
                return path
            no_issue=reply('one.json','no_issue_observed',[])
            revision=reply('two.json','revise',['layout','links'])
            repeated=reply('duplicate.json','revise',['links','layout'],indent=2)
            wrong=reply('old.json','no_issue_observed',[],prior)
            clean=consolidate(source,ask,[no_issue])
            self.assertEqual(clean['state'],'reported_only')
            self.assertFalse(clean['publication_approved'])
            self.assertFalse(clean['reviewer_identity_verified'])
            paths=[no_issue,revision,repeated,wrong]
            retained={p.name:p.read_bytes() for p in folder.iterdir()}
            report=consolidate(source,ask,paths)
            self.assertEqual(report['state'],'hold')
            self.assertTrue(report['verified_artifact'])
            self.assertEqual(report['unique_recommendation_card_count'],2)
            self.assertEqual(report['issue_card_counts'],{'layout':1,'links':1})
            self.assertEqual(set(report['reasons']),{'mixed_recommendations','revision_suggested',
                                                     'duplicate_recommendation_card','invalid_or_stale_card'})
            self.assertNotIn('Private',str(report))
            self.assertNotIn('old.json',str(report))
            tool=Path(__file__).with_name('consolidate_epub_review_round.py').resolve()
            result=subprocess.run([sys.executable,'-X','utf8','-B',str(tool),str(source),str(ask),*(str(p) for p in paths)],
                                  cwd=folder,capture_output=True)
            self.assertEqual(result.returncode,2,result.stderr)
            self.assertEqual(json.loads(result.stdout),report)
            self.assertEqual({p.name:p.read_bytes() for p in folder.iterdir()},retained)
            other=folder/'other.epub'
            build_epub(BookSplit('Other artifact',[Chapter(0,'Chapter','Different body.')]),str(other))
            stale=consolidate(other,ask,[no_issue])
            self.assertEqual(stale['reasons'],['request_artifact_mismatch'])
            self.assertFalse(stale['verified_artifact'])
            self.assertFalse(stale['cards'])
