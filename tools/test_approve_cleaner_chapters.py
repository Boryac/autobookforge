from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from approve_cleaner_chapters import SCHEMA, approve_partial_chapters
from review_cleaner_chapters import inspect_selected_chapters
from review_cross_chapter_repetition import SCHEMA as SCOPE_SCHEMA


def serialized(value):
    return (json.dumps(value, ensure_ascii=True, indent=2) + "\n").encode("utf-8")


def sha(data):
    return sha256(data).hexdigest()


def fixture(first_heading="第一章 河岸", *, protect=False):
    headings = [first_heading, "第二章 未接受", "第三章 回廊", "第四章 未试算"]
    sections = [
        first_heading + "\r\n \r\n河岸  有字。\r\n仍需原样。\r\n\t\r\n\r\n",
        "第二章 未接受\r\n\r\n两个  空格不许改。\r\n\t\r\n",
        "第三章 回廊\r\n\u3000\r\n回廊  有字。\r\n收尾。\r\n \r\n",
        "第四章 未试算\r\n保持  最后的字节。\r\n",
    ]
    prefix = "\ufeff卷首文字。\r\n\r\n"
    raw = (prefix + "".join(sections)).encode("utf-8")
    line = prefix.count("\n") + 1
    confirmed = []
    for heading, text in zip(headings, sections):
        confirmed.append({"line": line, "heading": heading})
        line += text.count("\n")
    scope = serialized({"schema": SCOPE_SCHEMA, "source_sha256": sha(raw), "chapters": confirmed,
                        "protected_ranges": [{"kind": "poetry", "start_line": confirmed[2]["line"] + 2,
                                              "end_line": confirmed[2]["line"] + 2}] if protect else []})
    review = inspect_selected_chapters(raw, scope, "book.txt", [1, 2, 3], normalize_spaces=True)
    return raw, scope, review, [value.encode("utf-8") for value in sections], prefix.encode("utf-8")


def decision(raw, scope, report, ordinals):
    review = json.loads(report)
    acceptances = []
    for ordinal in ordinals:
        row = next(row for row in review["chapters"] if row["chapter_ordinal"] == ordinal)
        acceptances.append({"chapter_ordinal": ordinal, "decision": "accept",
                            "source_sha256": row["source_sha256"],
                            "fidelity_report_sha256": row.get("fidelity_report_sha256"),
                            "draft_utf8_sha256": row.get("draft_utf8_sha256")})
    return serialized({"schema": SCHEMA, "source_sha256": sha(raw), "scope_sha256": sha(scope),
                       "report_sha256": sha(report), "chapters": acceptances})


class ApproveCleanerChaptersTest(unittest.TestCase):
    def test_in_memory_two_individual_acceptances_preserve_every_unselected_raw_byte(self):
        raw, scope, review, originals, prefix = fixture()
        report = serialized(review)
        output, receipt = approve_partial_chapters(raw, scope, report, decision(raw, scope, report, [3, 1]), "book.txt")
        first = "第一章 河岸\r\n \r\n河岸 有字。\n仍需原样。\r\n\t\r\n\r\n".encode()
        third = "第三章 回廊\r\n\u3000\r\n回廊 有字。\n收尾。\r\n \r\n".encode()
        self.assertEqual(output, prefix + first + originals[1] + third + originals[3])
        self.assertEqual(receipt["output_sha256"], sha(output))
        self.assertEqual(receipt["source_sha256"], sha(raw))
        self.assertFalse(receipt["whole_book_cleaned"])
        self.assertFalse(receipt["publication_approved"])
        self.assertEqual([row["chapter_ordinal"] for row in receipt["changed_chapters"]], [1, 3])
        for entry in receipt["changed_chapters"]:
            self.assertGreater(entry["original_byte_end"], entry["original_byte_start"])
            original = raw[entry["original_byte_start"]:entry["original_byte_end"]]
            self.assertFalse(original.endswith(b"\r\n"))
            self.assertIn(b"  ", original)
        self.assertTrue(output.startswith(b"\xef\xbb\xbf"))

    def test_rejects_held_duplicate_unevaluated_and_truncated_acceptance(self):
        raw, scope, review, _, _ = fixture(protect=True)
        report = serialized(review)
        with self.assertRaisesRegex(ValueError, "held or its comparison"):
            approve_partial_chapters(raw, scope, report, decision(raw, scope, report, [1, 3]), "book.txt")
        with self.assertRaisesRegex(ValueError, "uniquely present"):
            approve_partial_chapters(raw, scope, report, decision(raw, scope, report, [1, 1]), "book.txt")
        malformed = json.loads(decision(raw, scope, report, [1]))
        malformed["chapters"][0]["chapter_ordinal"] = 4
        with self.assertRaisesRegex(ValueError, "uniquely present"):
            approve_partial_chapters(raw, scope, report, serialized(malformed), "book.txt")
        forged = deepcopy(review)
        forged["chapters"][0]["fidelity_report"]["truncated"] = True
        forged_report = serialized(forged)
        with self.assertRaisesRegex(ValueError, "held or its comparison"):
            approve_partial_chapters(raw, scope, forged_report, decision(raw, scope, forged_report, [1]), "book.txt")

    def test_recomputed_fidelity_catches_a_consistently_rehashed_false_report_and_stale_bounds(self):
        raw, scope, review, _, _ = fixture()
        modified = deepcopy(review)
        row = modified["chapters"][0]
        row["fidelity_report"]["line_tallies"]["equal_source_lines"] += 1
        row["fidelity_report_sha256"] = sha(serialized(row["fidelity_report"]))
        report = serialized(modified)
        with self.assertRaisesRegex(ValueError, "stale for the recomputed"):
            approve_partial_chapters(raw, scope, report, decision(raw, scope, report, [1]), "book.txt")
        modified = deepcopy(review)
        modified["chapters"][0]["source"]["byte_end"] -= 1
        report = serialized(modified)
        with self.assertRaisesRegex(ValueError, "source interval is stale"):
            approve_partial_chapters(raw, scope, report, decision(raw, scope, report, [1]), "book.txt")

    def test_exact_heading_change_from_actual_space_normalization_is_refused(self):
        raw, scope, review, _, _ = fixture("第一章  河岸")
        report = serialized(review)
        with self.assertRaisesRegex(ValueError, "changes the exact chapter heading"):
            approve_partial_chapters(raw, scope, report, decision(raw, scope, report, [1]), "book.txt")

    def test_cli_all_or_nothing_stale_original_and_no_clobber(self):
        raw, scope, review, _, _ = fixture(protect=True)
        report = serialized(review)
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source, scope_file, review_file, decision_file, output = (
                root / name for name in ("book.txt", "scope.json", "review.json", "decision.json", "partial.txt"))
            for path, value in ((source, raw), (scope_file, scope), (review_file, report)):
                path.write_bytes(value)
            tool = Path(__file__).with_name("approve_cleaner_chapters.py")
            args = [sys.executable, "-X", "utf8", "-B", str(tool), *map(str, (source, scope_file, review_file, decision_file, output))]
            decision_file.write_bytes(decision(raw, scope, report, [1, 3]))
            fail = subprocess.run(args, capture_output=True)
            self.assertNotEqual(fail.returncode, 0)
            self.assertFalse(output.exists())
            decision_file.write_bytes(decision(raw, scope, report, [1]))
            source.write_bytes(raw + "未审正文已被另行编辑。".encode())
            self.assertNotEqual(subprocess.run(args, capture_output=True).returncode, 0)
            self.assertFalse(output.exists())
            source.write_bytes(raw)
            before = source.stat().st_mtime_ns
            success = subprocess.run(args, check=True, capture_output=True)
            written = output.read_bytes()
            self.assertEqual(json.loads(success.stdout)["output_sha256"], sha(written))
            self.assertNotEqual(subprocess.run(args, capture_output=True).returncode, 0)
            self.assertEqual(output.read_bytes(), written)
            self.assertEqual(source.read_bytes(), raw)
            self.assertEqual(source.stat().st_mtime_ns, before)
