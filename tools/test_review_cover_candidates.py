import json
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from PIL import Image

from review_cover_candidates import review


class CoverReviewTest(unittest.TestCase):
    def test_exact_choice_veto_stale_and_no_clobber(self):
        with TemporaryDirectory() as directory:
            folder = Path(directory)
            candidates = []
            for key, size, color in (("ink", (600, 900), "red"), ("paper", (90, 110), "blue")):
                path = folder / (key + ".png")
                with Image.new("RGB", size, color) as cover:
                    cover.save(path)
                candidates.append(dict(id=key, png=path.name, sha256=sha256(path.read_bytes()).hexdigest(),
                                       source_label="Synthetic local proof"))
            data = dict(schema="autobookforge.cover-candidates.v1", intended_use="Private proof",
                        width_mm="50.8", height_mm="76.2", target_ppi=300, candidates=candidates)
            brief, decision, receipt = (folder / n for n in ("brief.json", "decision.json", "receipt.json"))
            brief.write_text(json.dumps(data), encoding="utf8")
            inspection = review(brief)
            self.assertEqual(len(list(folder.iterdir())), 3)
            self.assertEqual(inspection["candidates"][0]["effective_ppi"]["vertical"], "300.00")
            self.assertEqual(inspection["candidates"][0]["technical_holds"], [])
            self.assertEqual(len(inspection["candidates"][1]["technical_holds"]), 2)
            recorded = dict(schema="autobookforge.cover-decision.v1", brief_sha256=inspection["brief_sha256"],
                            reviewer="Synthetic reviewer", reason="Chosen from exact PNG proof")
            def decide(index, action, **changes):
                chosen = candidates[index]
                decision.write_text(json.dumps({**recorded, "candidate_id": chosen["id"],
                                                "candidate_sha256": chosen["sha256"], "decision": action,
                                                **changes}), encoding="utf8")
                return review(brief, decision=decision.name, output=receipt.name)

            with self.assertRaisesRegex(ValueError, "technical holds"):
                decide(1, "accept")
            with self.assertRaisesRegex(ValueError, "exact PNG hash"):
                decide(0, "accept", candidate_sha256=candidates[1]["sha256"])
            with self.assertRaisesRegex(ValueError, "exact brief"):
                decide(0, "accept", brief_sha256="0" * 64)
            self.assertFalse(receipt.exists())
            self.assertEqual(decide(1, "veto")["human_record"]["decision"], "veto")
            frozen = receipt.read_bytes()
            with self.assertRaises(FileExistsError):
                decide(0, "accept")
            self.assertEqual(receipt.read_bytes(), frozen)
            receipt = folder / "other.json"
            self.assertFalse(decide(0, "accept")["publication_approved"])
            changed = folder / candidates[0]["png"]
            changed.write_bytes(b"not a PNG")
            with self.assertRaisesRegex(ValueError, "digest differs"):
                review(brief)
            data["candidates"][0]["sha256"] = sha256(changed.read_bytes()).hexdigest()
            brief.write_text(json.dumps(data), encoding="utf8")
            with self.assertRaisesRegex(ValueError, "cannot fully decode"):
                review(brief)
