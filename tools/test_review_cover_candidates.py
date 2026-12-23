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

    def test_fully_transparent_exact_size_pngs_cannot_receive_acceptance(self):
        with TemporaryDirectory() as directory:
            folder = Path(directory)
            candidates = []
            for key in ("clear-rgba", "clear-palette", "partial-alpha"):
                path = folder / (key + ".png")
                if key == "clear-palette":
                    with Image.new("P", (600, 900), 0) as cover:
                        cover.putpalette([255, 0, 0] + [0] * 765)
                        cover.save(path, transparency=0)
                else:
                    with Image.new("RGBA", (600, 900), (255, 0, 0, 0)) as cover:
                        if key == "partial-alpha":
                            cover.putpixel((0, 0), (255, 0, 0, 255))
                        cover.save(path)
                candidates.append(dict(id=key, png=path.name, sha256=sha256(path.read_bytes()).hexdigest(),
                                       source_label="Synthetic local proof"))
            brief = folder / "brief.json"
            brief.write_text(json.dumps(dict(schema="autobookforge.cover-candidates.v1", intended_use="Private proof",
                                              width_mm="50.8", height_mm="76.2", target_ppi=300,
                                              candidates=candidates)), encoding="utf8")
            report = review(brief)
            for row in report["candidates"]:
                self.assertEqual(row["effective_ppi"], {"horizontal": "300.00", "vertical": "300.00"})
                self.assertIn("nonopaque-pixels-proof-on-intended-paper", row["advisories"])
                self.assertEqual(row["technical_holds"], [] if row["id"] == "partial-alpha" else
                                 ["fully-transparent-cover-image"])

            def decide(candidate, action, output):
                name = "decision.json"
                (folder / name).write_text(json.dumps(dict(
                    schema="autobookforge.cover-decision.v1", brief_sha256=report["brief_sha256"],
                    candidate_id=candidate["id"], candidate_sha256=candidate["sha256"], decision=action,
                    reviewer="Synthetic reviewer", reason="Exact decoded alpha control")), encoding="utf8")
                return review(brief, decision=name, output=output)

            for candidate in candidates[:2]:
                with self.subTest(candidate=candidate["id"]):
                    with self.assertRaisesRegex(ValueError, "technical holds"):
                        decide(candidate, "accept", "refused.json")
                    self.assertFalse((folder / "refused.json").exists())
            self.assertEqual(decide(candidates[0], "veto", "veto.json")["human_record"]["decision"], "veto")
            self.assertFalse(decide(candidates[2], "accept", "partial.json")["publication_approved"])
