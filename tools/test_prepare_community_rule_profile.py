from base64 import b64decode
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from manage_community_rule_versions import DECISION as VERSION_DECISION, compare_versions, record_choice
from prepare_community_rule_profile import CHOICES, PROFILE, prepare
from review_community_cleanup_literals import DECISION, approved, digest, encode, preview
from test_manage_community_rule_versions import make_version


def fixture():
    source = b"\xef\xbb\xbfBook\r\n\r\nexample one.\r\nexample two.\r\nKeep this protected note.\n"
    old = make_version((2, "example one.", "An old reading.", 10))
    new = make_version((2, "example one.", "Preferred reading.", 100),
                       (3, "example one.", "Not wanted.", 9),
                       (4, "example two.", "Alternate reading.", 5))
    comparison = compare_versions(old, new)
    conflict, = comparison["candidate"]["conflicts"]
    comparison_raw = encode(comparison)
    version = encode(record_choice(old, new, comparison_raw,
                     encode({"schema": VERSION_DECISION, "comparison_sha256": digest(comparison_raw),
                             "target": "candidate", "conflict_choices": {conflict["pattern_sha256"]: "2"}})))
    profile = {"schema": PROFILE, "source_sha256": digest(source), "rules_sha256": digest(new.raw_rules),
               "inventory_sha256": digest(new.raw_inventory), "provenance_sha256": digest(new.raw_provenance),
               "version_receipt_sha256": digest(version), "book": "Synthetic book", "site": "Personal archive",
               "category": "Reference", "rule_priority": ["2"], "protected_lines": [2], "protected_words": ["protected note"]}
    return (source, new.raw_rules, new.raw_inventory, new.raw_provenance, version), profile


def choose(id="2", line=3):
    return encode({"schema": CHOICES, "choices": [{"rule_id": id, "line": line}]})



def preview_contract():
    original, profile = fixture()
    # Preserve the field order and exact UTF-8 JSON bytes emitted by Studio.
    raw_profile = (json.dumps({"schema": profile["schema"], "book": profile["book"],
                              **{key: value for key, value in profile.items()
                                 if key not in ("schema", "book", "site", "category")}},
                              ensure_ascii=False, indent=2) + "\n").encode()
    raw_choices = (json.dumps({"schema": CHOICES, "choices": [{"rule_id": "2", "line": 3}]}, indent=2) + "\n").encode()
    selection = prepare(*original, raw_profile, raw_choices)
    report, _ = preview(*original[:4], selection, version_receipt=original[4], profile_raw=raw_profile)
    return dict(zip(("source", "rules", "inventory", "provenance", "version",
                     "profile", "choices", "selection", "report"),
                    (*original, raw_profile, raw_choices, selection, encode(report)), strict=True))


class ScopedRuleProfileTest(unittest.TestCase):
    def test_studio_preview_contract_regenerates_exact_bytes_and_rejects_protected_input(self):
        path = Path(__file__).resolve().parents[1] / "studio/src/core/fixtures/community-profile-preview.fixture.json"
        raw = path.read_bytes()
        self.assertLessEqual(len(raw), 16 * 1024)
        stored = {key: b64decode(value, validate=True) for key, value in json.loads(raw).items()}
        self.assertEqual(stored, preview_contract())
        source, rules, inventory, provenance, version = (stored[key] for key in
            ("source", "rules", "inventory", "provenance", "version"))
        with self.assertRaisesRegex(ValueError, "explicit selection must bind"):
            preview(source + b"New note.", rules, inventory, provenance, stored["selection"],
                    version_receipt=version, profile_raw=stored["profile"])
        fenced = source.replace(b"example one.\r\n", b"~~~text\r\nexample one.\r\n~~~\r\n", 1)
        fenced_profile = json.loads(stored["profile"])
        fenced_profile["source_sha256"] = digest(fenced)
        with self.assertRaisesRegex(ValueError, "protected line or replacement"):
            prepare(fenced, rules, inventory, provenance, version, encode(fenced_profile), choose(line=4))


    def test_actual_local_tools_compile_profile_preview_and_apply_without_config_changes(self):
        original, profile = fixture()
        raw_profile = encode(profile)
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            paths = [d / n for n in ("book.txt", "rules.json", "inventory.json", "rights.json", "version.json",
                                      "profile.json", "choices.json")]
            bytes_in = (*original, raw_profile, choose())
            for path, raw in zip(paths, bytes_in, strict=True):
                path.write_bytes(raw)
            output, review, decision, candidate = (d / n for n in ("selection.json", "review.json", "author.json", "candidate.txt"))
            tool = Path(__file__).with_name("prepare_community_rule_profile.py")
            result = subprocess.run([sys.executable, "-B", str(tool), *map(str, (*paths, output))], capture_output=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            selection = json.loads(output.read_bytes())
            self.assertEqual(selection["protected_lines"], [2, 5])
            self.assertEqual(selection["profile"], {"book": "Synthetic book", "site": "Personal archive",
                              "category": "Reference", "sha256": digest(raw_profile), "rule_priority": ["2"]})
            review_tool = Path(__file__).with_name("review_community_cleanup_literals.py")

            def run(action, *tail):
                return subprocess.run([sys.executable, "-B", str(review_tool), action,
                    *map(str, (*paths[:4], output, *tail)), "--version-receipt", str(paths[4]), "--profile", str(paths[5])],
                    capture_output=True)

            result = run("preview", review)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertFalse(candidate.exists())
            approved_report = review.read_bytes()
            decision.write_bytes(encode({"schema": DECISION, "decision": "accept", "review_sha256": digest(approved_report),
                                         "output_sha256": json.loads(approved_report)["output_sha256"]}))
            result = run("apply", review, decision, candidate)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(candidate.read_bytes(), original[0].replace(b"example one.", b"Preferred reading.", 1))
            self.assertEqual([p.read_bytes() for p in paths], list(bytes_in))
            self.assertFalse((d / "config.yaml").exists())
            self.assertEqual(json.loads(approved_report)["profile"]["sha256"], digest(raw_profile))

    def test_presets_cannot_cross_books_weaken_protections_or_choose_conflict_losers(self):
        originals, profile = fixture()
        raw_profile = encode(profile)
        valid = prepare(*originals, raw_profile, choose())
        review, _ = preview(*originals[:4], valid, version_receipt=originals[4], profile_raw=raw_profile)
        raw_review = encode(review)
        decision = encode({"schema": DECISION, "decision": "accept", "review_sha256": digest(raw_review),
                           "output_sha256": review["output_sha256"]})
        with self.assertRaises(ValueError):
            approved((*originals[:4], valid), raw_review, decision, version_receipt=originals[4],
                     profile_raw=encode(dict(profile, site="Different label")))
        with self.assertRaisesRegex(ValueError, "exact book"):
            prepare(originals[0] + b"\n", *originals[1:], raw_profile, choose())
        with self.assertRaisesRegex(ValueError, "protection policy"):
            preview(*originals[:4], encode(dict(json.loads(valid), protected_lines=[])),
                    version_receipt=originals[4], profile_raw=raw_profile)
        for scope, choice in ((profile, choose("4", 4)),
                              (dict(profile, rule_priority=["3"]), choose("3")),
                              (dict(profile, protected_words=["example one."]), choose()),
                              (dict(profile, protected_words=["Preferred reading."]), choose())):
            with self.subTest(scope=scope), self.assertRaises(ValueError):
                prepare(*originals, encode(scope), choice)
