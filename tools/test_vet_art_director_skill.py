from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from test_vet_whole_book_design_selection import fixture
from test_export_approved_whole_book_design import decision, files
from export_approved_whole_book_design import export
import json
from vet_art_director_skill import prepare


class ArtDirectorSkillTest(unittest.TestCase):
    def test_actual_standard_native_receipt_can_be_independently_author_approved(self):
        with TemporaryDirectory() as folder:
            root=Path(folder)
            fixture(root)
            paths=files(root)
            out=prepare(*paths[:4])
            self.assertFalse(out["publication_approved"])
            self.assertEqual(out["skill"],"skill-art-director")
            receipt=paths[3].read_bytes()
            record=json.loads(receipt)
            self.assertEqual(record["selected_bundle"]["id"],"images")
            self.assertFalse(paths[-1].exists())
            paths[4].write_text(json.dumps(decision(receipt,record)),encoding="utf8")
            result=export(*paths)
            self.assertFalse(result["publication_approved"])
            self.assertTrue(paths[-1].exists())
            with self.assertRaises((ValueError,FileExistsError)):
                prepare(*paths[:4])
