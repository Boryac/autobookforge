from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from PIL import Image
from autobookforge.cover import design_render
from autobookforge.llm.tasks.cover_params import DEFAULT_DESIGN, normalize_design
from vet_python_cover_suggestion import POLICY_SCHEMA, vet

BASE = deepcopy(DEFAULT_DESIGN)
ALTERNATE = deepcopy(BASE)
ALTERNATE.update(layout="top_heavy", accent="#ae452c")
ALTERNATE["background"] = {"type": "solid", "colors": ["#f6f0e4", "#f6f0e4"], "pattern": "none"}
ALTERNATE["title_font"].update(size=152)
ALTERNATE["author_font"].update(size=60)


def pack(value):
    return json.dumps(value, ensure_ascii=True).encode()


def policy(base=BASE, allowed=(ALTERNATE,)):
    return pack({"schema": POLICY_SCHEMA, "baseline": base, "allowed": list(allowed)})


class VetPythonCover(unittest.TestCase):
    def test_real_cli_only_emits_exact_params_then_actual_renderer_uses_candidate(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            author, model, receipt = [root / n for n in ("author.json", "model.json", "candidate.json")]
            author.write_bytes(policy())
            model.write_bytes(pack(ALTERNATE))
            cli = [sys.executable, "-B", str(Path(__file__).with_name("vet_python_cover_suggestion.py")),
                   *map(str, (author, model, receipt))]
            subprocess.run(cli, check=True, capture_output=True)
            raw = receipt.read_bytes()
            data = json.loads(raw)
            design = data["suggestion"]
            self.assertEqual(data["policy_sha256"], sha256(author.read_bytes()).hexdigest())
            self.assertEqual(data["suggestion_sha256"], sha256(model.read_bytes()).hexdigest())
            self.assertEqual(design, ALTERNATE)
            self.assertEqual(normalize_design(design), design)
            self.assertEqual(set(root.iterdir()), {author, model, receipt})
            self.assertFalse(data["publication_approved"])
            self.assertTrue(data["requires_deterministic_rendered_comparison_and_human_review"])
            self.assertNotEqual(subprocess.run(cli, capture_output=True).returncode, 0)
            self.assertEqual(receipt.read_bytes(), raw)
            render_target = root / "separate-actual-proof.png"
            with patch.object(design_render, "_font", wraps=design_render._font) as fonts:
                design_render.render_design_cover("Tide Records", "Local Author", str(render_target),
                                                 design=design, width=800, height=1040,
                                                 logo_path=str(root / "absent-logo.png"), seed=7)
                self.assertEqual(fonts.call_args_list[0].args, (76, "serif", 600))
                self.assertEqual(fonts.call_args_list[1].args, (30, "sans", 500))
            with Image.open(render_target) as actual:
                actual.load()
                self.assertEqual((actual.format, actual.size), ("PNG", (800, 1040)))
                self.assertEqual(actual.getpixel((0, 0)), (174, 69, 44))

    def test_default_keeper_and_no_merged_bundles(self):
        self.assertTrue(vet(policy(), pack(BASE))["matches_baseline_parameters"])
        hybrid = deepcopy(ALTERNATE)
        hybrid["accent"] = BASE["accent"]
        with self.assertRaisesRegex(ValueError, "one complete"):
            vet(policy(), pack(hybrid))

    def test_rejects_normalization_fallbacks_extra_fields_and_bad_types(self):
        bad_designs = []
        for key, value in (
            ("layout", "spiral"), ("title", "new generated title"), ("artwork", "u.png"), ("style", "https://url.test"),
            ("accent", "#ABCDEF"), ("background", {"type": "solid", "colors": ["#f6f0e4"], "pattern": "none"}),
            ("background", {"type": "solid", "colors": ["#f6f0e4", "#f0e9d8"], "pattern": "none"}),
            ("background", {"type": "pattern", "colors": ["#f6f0e4", "#f6f0e4"], "pattern": "invalid"}),
        ):
            bad_designs.append(dict(ALTERNATE, **{key: value}))
        for key, value in (("size", 60), ("size", True), ("weight", 120), ("color", "url(x)"), ("family", "file.ttf")):
            item = deepcopy(ALTERNATE)
            item["title_font"][key] = value
            bad_designs.append(item)
        for item in bad_designs:
            with self.subTest(item=item), self.assertRaises(ValueError):
                vet(policy(allowed=(item,)), pack(item))
        with self.assertRaises(ValueError):
            vet(policy(), pack(BASE).replace(b'"layout": "center"', b'"layout": "center", "layout": "center"'))
