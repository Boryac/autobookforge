from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from vet_art_direction_suggestion import POLICY_SCHEMA, vet

BASE = {
    "style_sheet": {
        "name": "Paper A", "palette": {"background": "#F7F5EF", "foreground": "#242727", "accent": "#466A70"},
        "typography": {"display_family": "Source Han Serif SC", "body_family": "Source Han Serif SC"},
        "motif": "Minimal", "line_weight": 1, "density": 0.2, "corner_radius": 0,
    }
}
ALTERNATE = deepcopy(BASE)
ALTERNATE["style_sheet"].update(name="Paper B", motif="Landscape", density=0.4)
ALTERNATE["style_sheet"]["palette"]["accent"] = "#884328"


def pack(value):
    return json.dumps(value, ensure_ascii=True).encode()


def author_policy(baseline=BASE, allowed=(ALTERNATE,)):
    return pack({"schema": POLICY_SCHEMA, "baseline": baseline, "allowed": list(allowed)})


class VetArtDirection(unittest.TestCase):
    def test_real_cli_retains_exact_approved_alternative_and_does_not_render(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            policy, suggestion, candidate = [root / n for n in ("policy.json", "model.json", "candidate.json")]
            policy.write_bytes(author_policy())
            suggestion.write_bytes(pack(ALTERNATE))
            cli = [sys.executable, "-B", str(Path(__file__).with_name("vet_art_direction_suggestion.py")),
                   *map(str, (policy, suggestion, candidate))]
            subprocess.run(cli, check=True, capture_output=True)
            saved = candidate.read_bytes()
            data = json.loads(saved)
            self.assertEqual(data["policy_sha256"], sha256(policy.read_bytes()).hexdigest())
            self.assertEqual(data["suggestion_sha256"], sha256(suggestion.read_bytes()).hexdigest())
            self.assertEqual(data["suggestion"], ALTERNATE)
            self.assertFalse(data["matches_baseline_parameters"])
            self.assertFalse(data["publication_approved"])
            self.assertTrue(data["requires_deterministic_render_and_visual_review"])
            self.assertEqual(set(root.iterdir()), {policy, suggestion, candidate})
            self.assertNotEqual(subprocess.run(cli, capture_output=True).returncode, 0)
            self.assertEqual(candidate.read_bytes(), saved)

    def test_valid_guarded_skill_fixture_matches_author_baseline(self):
        fixture = (Path(__file__).parents[1] / "skills/examples/guarded-editorial-design/fixtures/base-style-retained.json").read_bytes()
        author = author_policy(json.loads(fixture), ())
        self.assertTrue(vet(author, fixture)["matches_baseline_parameters"])

    def test_refuses_unapproved_mix_and_match_and_every_unsafe_shape_even_if_policy_allows(self):
        mixed = deepcopy(ALTERNATE)
        mixed["style_sheet"]["palette"]["accent"] = BASE["style_sheet"]["palette"]["accent"]
        with self.assertRaisesRegex(ValueError, "one complete"):
            vet(author_policy(), pack(mixed))
        fields = {
            "name": "new style https://example.test",
            "density": True,
            "corner_radius": 1.1,
            "line_weight": 9,
            "motif": "Unknown",
            "typography": {"display_family": "serif; url(x)", "body_family": "serif"},
            "palette": {"background": "url(x)", "foreground": "#242727", "accent": "#466A70"},
            "css": "body { color:red }",
            "background_asset": "file.png",
            "reason": "Generated description.",
        }
        for key, value in fields.items():
            bad = deepcopy(ALTERNATE)
            bad["style_sheet"][key] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                vet(author_policy(allowed=(bad,)), pack(bad))
        for ambiguous in (
            pack(BASE).replace(b'"density": 0.2', b'"density": 0.2, "density": 0.2'),
            pack(BASE).replace(b'"density": 0.2', b'"density": NaN'),
            pack(BASE).replace(b'"density": 0.2', b'"density": 0.2000001'),
        ):
            with self.assertRaises(ValueError):
                vet(author_policy(), ambiguous)
