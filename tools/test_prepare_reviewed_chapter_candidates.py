from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest import TestCase
from test_approve_cleaner_chapters import fixture, serialized
from prepare_reviewed_chapter_candidates import candidates, h


class ChapterCandidateTest(TestCase):
    def test_exact_actual_cli_unapproved_candidates(self):
        raw,scope,review,_,_=fixture()
        with TemporaryDirectory() as temp:
            root=Path(temp); book,manifest,report=[root/name for name in ("book.txt","scope.json","review.json")]
            book.write_bytes(raw);manifest.write_bytes(scope);report.write_bytes(serialized(review))
            out=root/"previews"
            cmd=[sys.executable,"-B",str(Path(__file__).with_name("prepare_reviewed_chapter_candidates.py")),
                 *map(str,(book,manifest,report,out)),"--chapter","1","--chapter","3"]
            subprocess.run(cmd,check=True,capture_output=True)
            receipt=json.loads((out/"receipt.json").read_bytes())
            self.assertEqual([x["chapter_ordinal"] for x in receipt["chapters"]],[1,3])
            self.assertFalse(receipt["publication_approved"])
            self.assertEqual(receipt["report_sha256"],h(report.read_bytes()))
            for row in receipt["chapters"]:
                self.assertEqual(h((out/row["file"]).read_bytes()),row["draft_utf8_sha256"])
            self.assertEqual(book.read_bytes(),raw)
            self.assertFalse((out/"chapter-0002-unapproved.txt").exists())
            self.assertNotEqual(subprocess.run(cmd,capture_output=True).returncode,0)

    def test_held_unknown_or_changed_report_never_produces_bundle(self):
        raw,scope,review,_,_=fixture(protect=True)
        old=serialized(review)
        for ids in ([3],[4],[1,1]):
            with self.subTest(ids=ids),self.assertRaises(ValueError):
                candidates(raw,scope,old,"book.txt",ids)
        review["chapters"][0]["fidelity_report"]["line_tallies"]["equal_source_lines"]+=1
        with self.assertRaises(ValueError):
            candidates(raw,scope,serialized(review),"book.txt",[1])
