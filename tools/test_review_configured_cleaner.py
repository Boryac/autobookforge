import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from autobookforge.core.cleaner_fidelity import evaluate
from review_configured_cleaner import DECISION, approved, digest, encode, review


CONFIG = b"site_names: [UniqueShelf, ProtectedShelf]\npromo_fragments: []\nad_keywords: []\nprotect_words: [ProtectedShelf]\n"
SOURCE = ("\u7b2c\u4e00\u7ae0 Shelf\r\n\r\n"
          "A normal opening sentence.\r\n\r\nUniqueShelf\r\nProtectedShelf\r\n"
          "UniqueShelf is discussed as a source in this paragraph.\r\n").encode("utf8")


class ConfiguredCleanerReviewTest(unittest.TestCase):
    def test_actual_production_candidate_uses_only_explicit_literals_and_preview_commit_are_separate(self):
        source_pin, config_pin = digest(SOURCE), digest(CONFIG)
        _, baseline = evaluate(SOURCE, "source.txt", remove_ads=True)
        self.assertIn(b"\nUniqueShelf\n", baseline)
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            source, config, review_path, preview_path, decision, output = (d / path for path in
                ("source.txt", "chosen.yaml", "review.json", "unapproved.txt", "author.json", "candidate.txt"))
            source.write_bytes(SOURCE)
            config.write_bytes(CONFIG)
            tool = Path(__file__).with_name("review_configured_cleaner.py")
            def run(action, *tail):
                return subprocess.run([sys.executable, "-B", str(tool), action, str(source), str(config),
                    "--source-sha256", source_pin, "--config-sha256", config_pin, *map(str, tail)], capture_output=True)
            previewed = run("preview", review_path, "--draft-preview", preview_path)
            self.assertEqual(previewed.returncode, 0, previewed.stderr)
            self.assertFalse(output.exists())
            raw_review, raw_preview = review_path.read_bytes(), preview_path.read_bytes()
            self.assertNotIn(b"\nUniqueShelf\n", raw_preview)
            self.assertIn(b"ProtectedShelf", raw_preview)
            self.assertIn(b"UniqueShelf is discussed as a source", raw_preview)
            report = json.loads(raw_review)
            self.assertEqual(report["fidelity"]["production_cleaner_stats"]["ads_removed"], 1)
            self.assertEqual(report["draft_sha256"], digest(raw_preview))
            self.assertFalse(report["defaults_loaded"])
            record = {"schema": DECISION, "decision": "accept", "source_sha256": source_pin, "config_sha256": config_pin,
                      "review_sha256": digest(raw_review), "draft_sha256": digest(raw_preview)}
            decision.write_bytes(encode(dict(record, decision="veto")))
            self.assertNotEqual(run("apply", review_path, decision, output).returncode, 0)
            self.assertFalse(output.exists())
            decision.write_bytes(encode(record))
            accepted = run("apply", review_path, decision, output)
            self.assertEqual(accepted.returncode, 0, accepted.stderr)
            self.assertEqual(output.read_bytes(), raw_preview)
            self.assertNotEqual(run("apply", review_path, decision, output).returncode, 0)
            self.assertEqual((source.read_bytes(), config.read_bytes()), (SOURCE, CONFIG))

    def test_missing_lists_extra_patterns_and_stale_inputs_are_refused(self):
        for config in (b"site_names: []\n", CONFIG + b"extra_patterns: ['(a+)+$']\n"):
            with (self.subTest(config=config), patch("review_configured_cleaner.evaluate_configured") as cleaner,
                  self.assertRaises(ValueError)):
                review(SOURCE, "source.txt", config, "yaml", source_sha256=digest(SOURCE), config_sha256=digest(config))
            cleaner.assert_not_called()
        source_pin, config_pin = digest(SOURCE), digest(CONFIG)
        report, candidate = review(SOURCE, "source.txt", CONFIG, "yaml", source_sha256=source_pin, config_sha256=config_pin)
        receipt = encode(report)
        decision = encode({"schema": DECISION, "decision": "accept", "source_sha256": source_pin, "config_sha256": config_pin,
                           "review_sha256": digest(receipt), "draft_sha256": digest(candidate)})
        for source, config, name in ((SOURCE+b"\n", CONFIG, "source.txt"), (SOURCE, CONFIG+b"\n", "source.txt"),
                                     (SOURCE, CONFIG, "different.txt")):
            with self.subTest(name=name), self.assertRaises(ValueError):
                approved(source, name, config, "yaml", receipt, decision,
                         source_sha256=source_pin, config_sha256=config_pin)

    def test_populated_json_uses_same_actual_cleaner_as_equivalent_yaml(self):
        equivalent = json.dumps({"site_names": ["UniqueShelf", "ProtectedShelf"], "promo_fragments": [],
                                 "ad_keywords": [], "protect_words": ["ProtectedShelf"], "extra_patterns": []}).encode()
        yaml, out = review(SOURCE, "source.txt", CONFIG, "yaml", source_sha256=digest(SOURCE), config_sha256=digest(CONFIG))
        js, out2 = review(SOURCE, "source.txt", equivalent, "json", source_sha256=digest(SOURCE), config_sha256=digest(equivalent))
        self.assertEqual(out, out2)
        self.assertEqual(yaml["fidelity"], js["fidelity"])
        self.assertNotEqual(yaml["config_sha256"], js["config_sha256"])
