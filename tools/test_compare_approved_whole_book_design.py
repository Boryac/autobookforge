import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from check_editorial_design_candidate import parse_review
from compare_approved_whole_book_design import prepare_pair
from test_export_approved_whole_book_design import decision, files
from test_vet_whole_book_design_selection import fixture, h, put
from vet_whole_book_design_selection import encode_receipt, evaluate


def approve(root, *, common_assets=False, same_style=False, baseline_selected=False):
    policy, images = fixture(root)
    if common_assets:
        policy["candidates"][0]["openers"] = policy["candidates"][1]["openers"]
    if same_style:
        policy["candidates"][1]["style"] = policy["candidates"][0]["style"]
    if baseline_selected:
        put(root, "model.json", {"candidate_id": "quiet"})
    put(root, "policy.json", policy)
    paths = files(root)
    prior = evaluate(*paths[:4])
    receipt = encode_receipt(prior)
    paths[3].write_bytes(receipt)
    put(root, "decision.json", decision(receipt, prior))
    return paths[:5], images


class ApprovedWholeBookPair(unittest.TestCase):
    def test_actual_two_epubs_change_styles_only_and_pin_manual_dossier(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            paths, images = approve(root, common_assets=True)
            destination = root / "comparison"
            cli = [sys.executable, "-B", str(Path(__file__).with_name("compare_approved_whole_book_design.py")),
                   *map(str, paths), str(destination)]
            run = subprocess.run(cli, capture_output=True)
            self.assertEqual(run.returncode, 0, run.stderr.decode("utf-8", errors="replace"))
            report = json.loads(run.stdout)
            self.assertEqual(report["state"], "awaiting_human_visual_review")
            self.assertEqual(report["comparison"]["state"], "matched_scope")
            self.assertEqual(report["comparison"]["images"]["state"], "unchanged")
            self.assertEqual(report["inline_asset_evidence_still_required"], 2)
            self.assertFalse(report["publication_approved"])
            dossier = (destination / "dossier.json").read_bytes()
            self.assertEqual(h(dossier), report["dossier_sha256"])
            review = parse_review(dossier)
            self.assertEqual(review["visual_verdict"], "not_reviewed")
            self.assertEqual(review["inline_assets"], [])
            self.assertEqual(review["baseline_sha256"], h((destination / "baseline.epub").read_bytes()))
            self.assertEqual(review["candidate_sha256"], h((destination / "candidate.epub").read_bytes()))
            with ZipFile(destination / "baseline.epub") as base, ZipFile(destination / "candidate.epub") as alt:
                self.assertNotEqual(base.read("EPUB/style/main.css"), alt.read("EPUB/style/main.css"))
                for i, image in enumerate(images, 1):
                    name = f"EPUB/images/figure-{i:03d}.png"
                    self.assertEqual(h(base.read(name)), image["sha256"])
                    self.assertEqual(h(alt.read(name)), image["sha256"])
            self.assertEqual({p.name for p in destination.iterdir()},
                             {"baseline.epub", "candidate.epub", "comparison.json", "dossier.json"})
            self.assertNotEqual(subprocess.run(cli, capture_output=True).returncode, 0)
            self.assertEqual((destination / "dossier.json").read_bytes(), dossier)

    def test_different_structure_or_no_style_change_does_not_render(self):
        for options, error in (({}, "different structural"), ({"common_assets": True, "same_style": True}, "no distinct"),
                               ({"baseline_selected": True}, "no distinct")):
            with self.subTest(options=options), tempfile.TemporaryDirectory() as temp:
                root = Path(temp)
                paths, _ = approve(root, **options)
                target = root / "unused"
                with patch("compare_approved_whole_book_design.render_frozen_epub", side_effect=AssertionError("must not render")):
                    with self.assertRaisesRegex(ValueError, error):
                        prepare_pair(*paths, target)
                self.assertFalse(target.exists())
