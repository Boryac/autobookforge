from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import yaml

from validate_local_cleanup_config import MAX_BYTES, MAX_ITEMS, validate


class LocalCleanupConfigValidationTest(unittest.TestCase):
    def test_exact_supported_yaml_json_shapes_preserve_counts_and_never_execute_patterns(self):
        raw_yaml = (b"\xef\xbb\xbfsite_names: ['Notebook']\n"
                    b"promo_fragments: ['Read the bulletin']\n"
                    b"ad_keywords: []\nprotect_words: ['true', 'copyright']\n"
                    b"extra_patterns: ['[', '(a+)+$']\n")
        raw_json = json.dumps({"site_names": ["Notebook"], "promo_fragments": ["Read the bulletin"], "ad_keywords": [],
                               "protect_words": ["true", "copyright"], "extra_patterns": ["[", "(a+)+$"]}).encode()
        with (patch.object(yaml.SafeLoader, "construct_object", side_effect=AssertionError("constructors forbidden")),
              patch("autobookforge.core.boilerplate.AdConfig.load", side_effect=AssertionError("runtime loader forbidden")),
              patch("autobookforge.corrector.rule_engine.load_rules", side_effect=AssertionError("regex engine forbidden"))):
            results = [validate(raw, format_id) for raw, format_id in ((raw_yaml, "yaml"), (raw_json, "json"))]
        counts = {"site_names": 1, "promo_fragments": 1, "ad_keywords": 0, "protect_words": 2, "extra_patterns": 2}
        for raw, result in zip((raw_yaml, raw_json), results, strict=True):
            self.assertEqual(result["counts"], counts)
            self.assertEqual(result["sha256"], sha256(raw).hexdigest())
            self.assertEqual(result["extra_patterns_held"], 2)
            self.assertFalse(result["defaults_loaded"])
            self.assertFalse(result["configuration_changed"])
            self.assertEqual(result["activated"], 0)
            self.assertNotIn("(a+)+$", str(result))

    def test_actual_bundled_ad_yaml_can_be_validated_without_using_it(self):
        path = Path(__file__).resolve().parents[1] / "configs/ad_patterns.yaml"
        raw = path.read_bytes()
        checked = validate(raw, "yaml")
        self.assertEqual(checked["counts"], {"site_names": 39, "promo_fragments": 28, "ad_keywords": 7,
                                             "protect_words": 0, "extra_patterns": 2})
        self.assertEqual(path.read_bytes(), raw)

    def test_duplicates_anchors_tags_typed_unknown_and_limits_are_refused(self):
        invalid_yaml = (b"protect_words: [one]\nprotect_words: [two]\n",
                        b"protect_words: &first [one]\nsite_names: *first\n",
                        b"protect_words: !!python/object/apply:os.system ['not executed']\n",
                        b"protect_words: [on, 123, 2024-01-01]\n",
                        b"%YAML 1.1\n---\nprotect_words: [one]\n",
                        b"protect_words: [one]\n---\nprotect_words: [two]\n",
                        b"protect_words: [[one]]\n", b"unknown: [one]\n", b"protect_words: one\n",
                        b"protect_words: [*missing]\n", b"protect_words: [!!str one]\n")
        for fixture in invalid_yaml:
            with self.subTest(yaml=fixture), self.assertRaises(ValueError):
                validate(fixture, "yaml")
        invalid_json = (b'{"protect_words":["one"],"protect_words":["two"]}', b'{"ad_keywords":[NaN]}',
                        b'{"ad_keywords":[true]}', b'{"ad_keywords":["x","x"]}', b'{"protect_words":["line\\nnext"]}',
                        b"{}", b"\xff", b" " * (MAX_BYTES + 1),
                        json.dumps({"protect_words": [str(i) for i in range(MAX_ITEMS + 1)]}).encode())
        for fixture in invalid_json:
            with self.subTest(prefix=fixture[:60]), self.assertRaises(ValueError):
                validate(fixture, "json")

    def test_invalid_cli_writes_nothing_and_report_is_fresh_no_clobber(self):
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            source, output = d / "cleanup.yaml", d / "report.json"
            tool = Path(__file__).with_name("validate_local_cleanup_config.py")
            args = [sys.executable, "-B", str(tool), str(source), "--report", str(output)]
            invalid = b"protect_words: [false]\n"
            source.write_bytes(invalid)
            self.assertNotEqual(subprocess.run(args, capture_output=True).returncode, 0)
            self.assertFalse(output.exists())
            self.assertEqual(source.read_bytes(), invalid)
            original = b"protect_words: ['false']\n"
            source.write_bytes(original)
            accepted = subprocess.run(args, capture_output=True)
            self.assertEqual(accepted.returncode, 0, accepted.stderr)
            frozen = output.read_bytes()
            self.assertEqual(json.loads(frozen)["omitted_fields"], ["site_names", "promo_fragments", "ad_keywords", "extra_patterns"])
            self.assertNotEqual(subprocess.run(args, capture_output=True).returncode, 0)
            self.assertEqual(source.read_bytes(), original)
            self.assertEqual(output.read_bytes(), frozen)
