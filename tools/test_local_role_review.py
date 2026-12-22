from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
import json
from autobookforge.api.artifact_review import make_review_response
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit,Chapter
from local_role_review import prepare_round, inspect_round, accept_round, encode

class LocalRoleReviewTest(TestCase):
    def test_real_artifact_separate_role_request_bindings_and_holds(self):
        with TemporaryDirectory() as d:
            root=Path(d)
            epub=root/"book.epub"
            build_epub(BookSplit("Synthetic",[Chapter(0,"Chapter","Source stays unchanged.")]),str(epub),title_page=False)
            original=epub.read_bytes(); digest=sha256(original).hexdigest()
            folder=root/"round"
            roles=["editorial","proofreading","visual"]
            round_record=prepare_round(epub,digest,roles,folder)
            self.assertFalse(round_record["publication_approved"])
            manifest=folder/"round.json"
            result=inspect_round(epub,manifest,round_record['round_sha256'])
            self.assertEqual(result["state"],"hold")
            requests=[]
            for role in roles:
                ask=(folder/f"request-{role}.json").read_bytes()
                requests.append(json.loads(ask)["request_id"])
                response=make_review_response(ask,original,"no_issue_observed",[])
                (folder/f"response-{role}.json").write_text(json.dumps(response),encoding="utf8")
            self.assertEqual(len(set(requests)),3)
            result=inspect_round(epub,manifest,round_record['round_sha256'])
            self.assertEqual(result["state"],"ready_for_owner_review")
            self.assertFalse(result["publication_approved"])
            self.assertFalse(result["reviewer_identity_verified"])
            selection={"schema":"autobookforge.local-role-owner-decision.v1","decision":"accept",
                       "round_sha256":round_record["round_sha256"],"epub_sha256":digest,
                       "review_sha256":sha256(encode(result)).hexdigest()}
            decision_path=root/"decision.json";decision_path.write_bytes(encode(selection))
            accepted=accept_round(epub,manifest,round_record["round_sha256"],decision_path,root/"candidate.zip")
            self.assertFalse(accepted["publication_approved"])
            from zipfile import ZipFile
            with ZipFile(root/"candidate.zip") as archive:
                self.assertEqual(archive.read("book.epub"),original)

            (folder/"response-visual.json").write_bytes((folder/"response-editorial.json").read_bytes())
            self.assertEqual(inspect_round(epub,manifest,round_record['round_sha256'])["state"],"hold")
            with self.assertRaises(ValueError):
                accept_round(epub,manifest,round_record["round_sha256"],decision_path,root/"stale.zip")
            self.assertFalse((root/"stale.zip").exists())
            ask=(folder/"request-visual.json").read_bytes()
            (folder/"response-visual.json").write_text(json.dumps(make_review_response(ask,original,"revise",["layout"])),encoding="utf8")
            self.assertEqual(inspect_round(epub,manifest,round_record['round_sha256'])["state"],"hold")
            with self.assertRaises(ValueError):
                inspect_round(epub,manifest,"0"*64)
            self.assertEqual(epub.read_bytes(),original)
            with self.assertRaises((ValueError,FileExistsError)):
                prepare_round(epub,digest,roles,folder)
            self.assertFalse((root/"other").exists())
            with self.assertRaises(ValueError):
                prepare_round(epub,digest,["editorial","editorial","visual"],root/"other")
