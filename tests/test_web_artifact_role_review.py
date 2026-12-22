from base64 import b64decode
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from autobookforge.api.artifact_review import ReviewCardError, make_review_response, parse_review_request
from autobookforge.api.artifact_role_review import make_role_round_bundle
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter

sys.path.insert(0, str(Path(__file__).resolve().parents[1]/"tools"))
from local_role_review import inspect_round


class WebRoleBundleTest(unittest.TestCase):
    def test_actual_exact_epub_round_interoperates_with_existing_local_reviewer(self):
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            book=root/"private-source-name.epub"
            build_epub(BookSplit("Private source title",[Chapter(0,"Review chapter","Private source prose.")]),str(book))
            payload=book.read_bytes()
            digest=sha256(payload).hexdigest()
            roles=["editorial","proofreading","visual","accessibility","delivery"]
            packet=make_role_round_bundle(payload,digest,roles)
            self.assertEqual((packet["sha256"],packet["roles"],packet["bytes"]),(digest,roles,len(payload)))
            self.assertFalse(packet["reviewer_identity_verified"])
            self.assertFalse(packet["publication_approved"])
            data=b64decode(packet["zip_base64"],validate=True)
            self.assertEqual(len(data),packet["zip_bytes"])
            round_files=["request-"+role+".json" for role in roles]+["round.json","round-sha256.txt"]
            folder=root/"explicit-local-round"
            folder.mkdir()
            with ZipFile(BytesIO(data)) as zip_file:
                self.assertEqual(zip_file.namelist(),round_files)
                for name in round_files:
                    content=zip_file.read(name)
                    self.assertNotIn(b"Private source",content)
                    self.assertNotIn(b"private-source-name.epub",content)
                    (folder/name).write_bytes(content)
                manifest=zip_file.read("round.json")
                self.assertEqual(packet["round_sha256"],sha256(manifest).hexdigest())
                self.assertEqual(zip_file.read("round-sha256.txt"),(packet["round_sha256"]+"\n").encode())
                slots=json.loads(manifest)["slots"]
                self.assertEqual(len({slot["request_id"] for slot in slots}),5)
                for slot in slots:
                    original=zip_file.read(slot["request_file"])
                    self.assertEqual(sha256(original).hexdigest(),slot["request_sha256"])
                    self.assertEqual(parse_review_request(original)["request_id"],slot["request_id"])
            index=folder/"round.json"
            self.assertEqual(inspect_round(book,index,packet["round_sha256"])["state"],"hold")
            for role in roles:
                req=(folder/f"request-{role}.json").read_bytes()
                reply=make_review_response(req,payload,"no_issue_observed",[])
                (folder/f"response-{role}.json").write_text(json.dumps(reply),encoding="utf-8")
            approved=inspect_round(book,index,packet["round_sha256"])
            self.assertEqual(approved["state"],"ready_for_owner_review")
            self.assertFalse(approved["publication_approved"])
            (folder/"response-visual.json").write_bytes((folder/"response-editorial.json").read_bytes())
            self.assertEqual(inspect_round(book,index,packet["round_sha256"])["state"],"hold")
            self.assertEqual(book.read_bytes(),payload)
            with self.assertRaises(ReviewCardError):
                make_role_round_bundle(payload,digest,["editorial","visual","visual"])
            with self.assertRaises(ValueError):
                make_role_round_bundle(payload,"0"*64,roles)
