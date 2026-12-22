from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from unittest.mock import patch

from autobookforge.api.artifact_review import (
    REVIEW_CARD_LIMIT, ReviewCardError, make_review_request, make_review_response, validate_review_response,
)
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


def as_bytes(data):
    return json.dumps(data).encode("utf-8")


class OfflineReviewCardTests(TestCase):
    def test_real_archive_request_response_matches_only_exact_bytes_and_round(self):
        with TemporaryDirectory() as scratch:
            epub = Path(scratch, "private.epub")
            build_epub(BookSplit("Private title", [Chapter(0,"Private chapter","Private text.")]),str(epub))
            payload = epub.read_bytes()
        digest = sha256(payload).hexdigest()
        with patch("autobookforge.api.artifact_review.token_hex", side_effect=["1"*32,"2"*32]):
            request = as_bytes(make_review_request(payload,digest))
            another_request = as_bytes(make_review_request(payload,digest))
        response = as_bytes(make_review_response(request,payload,"revise",["layout","links"]))
        self.assertEqual(validate_review_response(response,request,payload,digest)["issues"],["layout","links"])
        self.assertNotIn(b"Private",request+response)
        with self.assertRaises(ReviewCardError):
            make_review_response(request,payload+b"x","no_issue_observed",[])
        for requested, actual, expected in (
            (another_request,payload,digest), (request,payload+b"x",digest), (request,payload,"0"*64),
        ):
            with self.assertRaises(ReviewCardError):
                validate_review_response(response,requested,actual,expected)
        for rejected in (
            b" "* (REVIEW_CARD_LIMIT+1), response.replace(b'{',b'{"schema":"duplicate",',1),
            as_bytes(dict(json.loads(response), associated_name="disallowed")),
            as_bytes(dict(json.loads(response), issues=["layout","layout"])),
            as_bytes(dict(json.loads(response), decision="approved")),
        ):
            with self.assertRaises(ReviewCardError):
                validate_review_response(rejected,request,payload,digest)
