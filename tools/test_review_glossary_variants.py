import hashlib
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from review_glossary_variants import MAX_PER_VARIANT, load_lexicon, review


def manifest(preferred, variants):
    return json.dumps({"terms": [{"preferred": preferred, "variants": variants}]}).encode()


class GlossaryVariantReviewTests(unittest.TestCase):
    def test_exact_offsets_and_digests_preserve_bom_crlf_case_and_punctuation(self):
        original = "\ufeff📚旧称\r\n新名和旧称，\n舊稱".encode()
        lexicon = manifest("新名", ["旧称"])
        report = review(original, lexicon)
        self.assertEqual(report["source_sha256"], hashlib.sha256(original).hexdigest())
        self.assertEqual(report["lexicon_sha256"], hashlib.sha256(lexicon).hexdigest())
        self.assertEqual(report["offset_unit"], "unicode_code_point")
        rows = report["matches"]
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["occurrences"], [{"start": 1, "end": 3}, {"start": 8, "end": 10}])
        for span in rows[0]["occurrences"]:
            self.assertEqual(original.decode("utf-8-sig")[span["start"]:span["end"]], "旧称")

    def test_ambiguous_mapping_refuses_and_more_positions_are_explicitly_omitted(self):
        for bad in (b'{"terms":[],"terms":[]}', manifest("New", ["new", "new"]), manifest("New Town", ["Town"])):
            with self.assertRaises(ValueError):
                load_lexicon(bad)
        data = review(b"a" * (MAX_PER_VARIANT + 3), manifest("bb", ["aa"]))
        self.assertEqual(len(data["matches"][0]["occurrences"]), MAX_PER_VARIANT)
        self.assertTrue(data["matches"][0]["truncated"])
        self.assertEqual(data["matches"][0]["occurrences"][:2], [{"start": 0, "end": 2}, {"start": 1, "end": 3}])

    def test_actual_cli_outputs_only_new_report_and_keeps_author_files(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            source, terms, out = (root / x for x in ("source.txt", "lexicon.json", "advice.json"))
            manuscript, lexicon = b"Old text; New text", manifest("New", ["Old"])
            source.write_bytes(manuscript)
            terms.write_bytes(lexicon)
            tool = Path(__file__).with_name("review_glossary_variants.py")
            cmd = [sys.executable, "-X", "utf8", "-B", str(tool), str(source), str(terms)]
            self.assertEqual(subprocess.run([*cmd, str(out)], capture_output=True).returncode, 0)
            frozen = out.read_bytes()
            self.assertEqual(json.loads(frozen)["matches"][0]["preferred"], "New")
            for destination in (out, source, terms):
                self.assertEqual(subprocess.run([*cmd, str(destination)], capture_output=True).returncode, 1)
            self.assertEqual(out.read_bytes(), frozen)
            self.assertEqual(source.read_bytes(), manuscript)
            self.assertEqual(terms.read_bytes(), lexicon)
