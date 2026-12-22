from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from prepare_gold_review import build_packet, write_packet, write_selected_rules
from editorial_proposal import approve
from review_repeated_paragraphs import SCHEMA


class GoldReviewTest(unittest.TestCase):
    def test_real_scoped_reviews_and_source_unchanged(self):
        raw=("\ufeff第一章 河岸\r\n\r\n迫不急待地记录。炼石台。\r\n\r\n"
             "潮水来。\r\n\r\n石岸静。\r\n\r\n潮水来。\r\n\r\n石岸静。\r\n\r\n"
             "第二章 城桥\r\n\r\n留下《未闭合的标记。\r\n\r\n第三章 岸上\r\n\r\n远处灯光。").encode("utf8")
        scope=json.dumps({"schema":SCHEMA,"source_sha256":sha256(raw).hexdigest(),"chapters":[1]}).encode()
        lex=json.dumps({"terms":[{"preferred":"练石台","variants":["炼石台"]}]}).encode()
        with TemporaryDirectory() as directory:
            root=Path(directory)
            src=root/"manuscript.txt";src.write_bytes(raw)
            out=root/"review.json"
            doc=write_packet(src,out,scope=scope,lexicon=lex)
            self.assertEqual(src.read_bytes(),raw)
            self.assertEqual(doc["source_sha256"],sha256(raw).hexdigest())
            self.assertEqual(doc,json.loads(out.read_bytes()))
            self.assertFalse(doc["publication_approved"])
            self.assertFalse(doc["llm_used"])
            self.assertEqual(doc["checks"]["repetition"]["report"]["findings"][0]["copies"],2)
            self.assertTrue(doc["checks"]["punctuation"]["report"]["findings"])
            self.assertEqual(doc["checks"]["terminology"]["report"]["matches"][0]["variant"],"炼石台")
            self.assertTrue(doc["checks"]["rule"]["report"]["rule_candidates"])
            self.assertEqual(doc,build_packet(raw,src.name,scope=scope,lexicon=lex))
            with self.assertRaises(FileExistsError):
                write_packet(src,out,scope=scope,lexicon=lex)
            candidate=doc["checks"]["rule"]["report"]["rule_candidates"][0]
            proposal=root/"proposal.json"
            write_selected_rules(src,out,proposal,[candidate["id"]],scope=scope,lexicon=lex)
            revised=approve(raw,proposal.read_bytes())
            self.assertNotEqual(raw,revised)
            self.assertEqual(src.read_bytes(),raw)
            self.assertIn(candidate["replacement"],revised.decode("utf-8-sig"))
            stale=root/"stale.json"
            changed=dict(doc,source_sha256="0"*64)
            stale.write_text(json.dumps(changed),encoding="utf8")
            with self.assertRaises(ValueError):
                write_selected_rules(src,stale,root/"badproposal.json",[candidate["id"]],scope=scope,lexicon=lex)
            self.assertFalse((root/"badproposal.json").exists())
            with self.assertRaises(ValueError):
                write_selected_rules(src,out,root/"badproposal.json",[candidate["id"]],lexicon=lex)
            self.assertFalse((root/"badproposal.json").exists())
            bad_scope=json.dumps({"schema":SCHEMA,"source_sha256":"0"*64,"chapters":[1]}).encode()
            with self.assertRaises(ValueError):
                write_packet(src,root/"bad.json",scope=bad_scope)
            self.assertFalse((root/"bad.json").exists())

    def test_oversize_rule_still_exposes_independent_checks(self):
        raw=("Chapter 1 Here\n"+"x"*135000+"\n《").encode()
        doc=build_packet(raw,"large.txt")
        self.assertEqual(doc["checks"]["rule"]["state"],"not_assessed")
        self.assertEqual(doc["checks"]["punctuation"]["state"],"collected")
        self.assertTrue(doc["checks"]["punctuation"]["report"]["findings"])
        self.assertEqual(doc["checks"]["terminology"]["state"],"not_requested")
        self.assertEqual(doc["checks"]["repetition"]["state"],"not_requested")
        self.assertIn("rule",doc["coverage_holds"])
        self.assertFalse(doc["publication_approved"])
