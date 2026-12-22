from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from PIL import Image
from autobookforge.llm.tasks.cover_params import DEFAULT_DESIGN
from prepare_vetted_python_cover_pair import HEIGHT, SCHEMA, WIDTH, render_inputs
from review_cover_candidates import evaluate, review
from vet_python_cover_suggestion import POLICY_SCHEMA

BASE = deepcopy(DEFAULT_DESIGN)
ALT = deepcopy(BASE)
ALT.update(layout="top_heavy", accent="#ae452c")


def data(value):
    return json.dumps(value, ensure_ascii=True).encode()


def inputs(base=BASE, candidate=ALT, **overrides):
    policy = data({"schema": POLICY_SCHEMA, "baseline": base, "allowed": [candidate]})
    suggestion = data(candidate)
    selection = {
        "schema": SCHEMA, "policy_sha256": sha256(policy).hexdigest(),
        "suggestion_sha256": sha256(suggestion).hexdigest(),
        "title": "Tide Records", "author": "Local Author", "intended_use": "Synthetic cover proof",
        "width_mm": "80", "height_mm": "128", "target_ppi": 300,
    }
    selection.update(overrides)
    return policy, suggestion, data(selection)


class VettedCoverPair(unittest.TestCase):
    def test_real_cli_produces_two_exact_pngs_compatible_with_human_veto(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            paths = [root / n for n in ("policy.json", "model.json", "selection.json")]
            for path, content in zip(paths, inputs()):
                path.write_bytes(content)
            target = root / "pair"
            tool = Path(__file__).with_name("prepare_vetted_python_cover_pair.py")
            cli = [sys.executable, "-B", str(tool), *map(str, paths), str(target)]
            receipt = json.loads(subprocess.run(cli, check=True, capture_output=True).stdout)
            self.assertEqual(receipt, json.loads((target / "receipt.json").read_bytes()))
            self.assertEqual(receipt["state"], "rendered_for_human_review_only")
            self.assertIsNone(receipt["human_record"])
            self.assertFalse(receipt["publication_approved"])
            self.assertEqual({path.name for path in target.iterdir()}, {"baseline.png", "candidate.png", "brief.json", "receipt.json"})
            brief = target / "brief.json"
            proof = evaluate(brief)
            self.assertEqual(proof["brief_sha256"], receipt["brief_sha256"])
            self.assertEqual(proof["book"], {"title": "Tide Records", "author": "Local Author"})
            self.assertEqual(receipt["book"], proof["book"])
            image = target / "candidate.png"
            selected = proof["candidates"][1]
            self.assertEqual(selected["technical_holds"], [])
            self.assertEqual(selected["sha256"], sha256(image.read_bytes()).hexdigest())
            with Image.open(image) as png:
                self.assertEqual(png.size, (WIDTH, HEIGHT))
                self.assertEqual(png.getpixel((0, 0)), (174, 69, 44))
            self.assertNotEqual(subprocess.run(cli, capture_output=True).returncode, 0)
            (target / "veto.json").write_bytes(data({
                "schema": "autobookforge.cover-decision.v1", "brief_sha256": proof["brief_sha256"],
                "candidate_id": "candidate", "candidate_sha256": selected["sha256"], "decision": "veto",
                "reviewer": "Synthetic reviewer", "reason": "Testing explicit human veto record",
            }))
            reviewed = review(brief, decision="veto.json", output="veto-receipt.json")
            self.assertEqual(reviewed["human_record"]["decision"], "veto")
            self.assertFalse(reviewed["publication_approved"])
            accepted_input = json.loads((target / "veto.json").read_bytes())
            accepted_input.update(decision="accept", reason="Testing explicit accept of a technically eligible synthetic proof")
            (target / "accept.json").write_bytes(data(accepted_input))
            accepted = review(brief, decision="accept.json", output="accept-receipt.json")
            self.assertEqual(accepted["human_record"]["candidate_sha256"], selected["sha256"])
            self.assertFalse(accepted["publication_approved"])
            image.write_bytes(image.read_bytes() + b"x")
            with self.assertRaisesRegex(ValueError, "digest differs"):
                evaluate(brief)

    def test_stale_selection_label_only_and_proof_typography_clamp_refused(self):
        with self.assertRaisesRegex(ValueError, "must pin"):
            render_inputs(*inputs(policy_sha256="0" * 64))
        with self.assertRaisesRegex(ValueError, "label-only"):
            render_inputs(*inputs(candidate=dict(BASE, style="Alternate label")))
        lower = deepcopy(ALT)
        lower["author_font"]["size"] = 28
        with self.assertRaisesRegex(ValueError, "would clamp"):
            render_inputs(*inputs(candidate=lower))
