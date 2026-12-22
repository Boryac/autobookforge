import unittest, json
from hashlib import sha256
from editorial_proposal import approve
from propose_source_restoration import review, encode, propose

def h(raw):
    return sha256(raw).hexdigest()

class SourceRestorationTest(unittest.TestCase):
    def test_exact_author_reference_context_only_and_no_source_mutation(self):
        working="第一章 手记\r\n\r\n他们沿着□□岸边走过。\r\n普通文字保留。".encode()
        reference="第一章 手记\n\n他们沿着河流岸边走过。\n".encode()
        plan={"schema":"autobookforge.author-source-restoration.v1","source_sha256":h(working),
              "reference_sha256":h(reference),"rows":[{"id":"rest-1","source_paragraph":2,"reference_paragraph":2,
              "before":"□□","reference_text":"河流","left":"沿着","right":"岸边"}]}
        raw=encode(plan)
        record=review(working,reference,raw)
        self.assertEqual(record["verified_ids"],["rest-1"])
        self.assertFalse(record["publication_approved"])
        self.assertIsNone(propose(working,reference,raw,b'{"candidate_id":"keep-baseline"}'))
        approved=propose(working,reference,raw,b'{"candidate_id":"rest-1"}')
        revised=approve(working,approved)
        self.assertIn("沿着河流岸边".encode(),revised)
        self.assertIn("普通文字保留".encode(),revised)
        self.assertEqual(revised.count(b"\r\n"),working.count(b"\r\n"))
        for changed in ('{"candidate_id":"rest-1","replacement":"猜测"}'.encode(), b'{"candidate_id":"unknown"}'):
            with self.assertRaises(ValueError):
                propose(working,reference,raw,changed)
        with self.assertRaises(ValueError):
            propose(working,reference+b"x",raw,b'{"candidate_id":"rest-1"}')
        plan["rows"][0]["reference_text"]="猜测"
        with self.assertRaises(ValueError):
            review(working,reference,encode(plan))
