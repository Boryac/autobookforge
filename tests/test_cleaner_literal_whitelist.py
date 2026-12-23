"""Exact source-bound literal whitelist for a separate, review-only cleaner candidate."""
from hashlib import sha256
import json
import unittest

from autobookforge.core.cleaner_literal_whitelist import evaluate_literal_whitelist


BOM = b"\xef\xbb\xbf"


def declaration(raw, terms):
    return json.dumps({
        "schema": "autobookforge.cleaner-literal-whitelist.v1",
        "source_sha256": sha256(raw).hexdigest(),
        "terms": terms,
    }, ensure_ascii=False).encode("utf8")


class CleanerLiteralWhitelistTest(unittest.TestCase):
    def test_preserves_exact_matching_body_and_hides_literal_values_in_report(self):
        raw = BOM + (
            "甲段是原文。\r\n"
            "  Literal[a.*] 私密文本  \r"
            "  literal[a.*] 小写非命中  \n"
            "  LiteralABC 不是字面匹配  \r\n"
            "请记住本站域名：www.example.com\n"
            "乙段是原文。"
        ).encode("utf8")
        scope = declaration(raw, ["Literal[a.*]"])
        result, candidate = evaluate_literal_whitelist(raw, "fixture.txt", scope, remove_ads=True)
        self.assertEqual(result["source_sha256"], sha256(raw).hexdigest())
        self.assertEqual(result["scope_sha256"], sha256(scope).hexdigest())
        self.assertEqual(result["draft_utf8_sha256"], sha256(candidate).hexdigest())
        self.assertEqual(result["protected_source_rows"], [2])
        self.assertIs(result["publication_approved"], False)
        self.assertTrue(candidate.startswith(BOM))
        self.assertIn("  Literal[a.*] 私密文本  ".encode("utf8"), candidate)
        self.assertNotIn("  literal[a.*] 小写非命中  ".encode("utf8"), candidate)
        self.assertNotIn("  LiteralABC 不是字面匹配  ".encode("utf8"), candidate)
        self.assertNotIn(b"example.com", candidate)
        report_text = json.dumps(result, ensure_ascii=False)
        self.assertNotIn("Literal[a.*]", report_text)
        self.assertNotIn("私密文本", report_text)
        self.assertFalse(result["truncated"])
        self.assertEqual(result["changed_span_count"], len(result["changed_spans"]))
        self.assertTrue(any(group["source"]["first_line"] <= 5 < group["source"]["end_line_exclusive"]
                            for group in result["changed_spans"]))
        self.assertFalse(any(group["source"]["first_line"] <= 2 < group["source"]["end_line_exclusive"]
                             for group in result["changed_spans"]))
        self.assertTrue(all(set(group["source"]) == {"first_line", "end_line_exclusive"}
                            and set(group["draft"]) == {"first_line", "end_line_exclusive"}
                            for group in result["changed_spans"]))

    def test_alignment_summary_is_capped_but_keeps_truthful_total(self):
        raw = ("\n".join(line for n in range(70) for line in (f"  DRAFT_{n:02}  ", f"ANCHOR_{n:02}"))
               + "\n HOLD ME ").encode("utf8")
        result, _ = evaluate_literal_whitelist(raw, "fixture.txt", declaration(raw, ["HOLD ME"]))
        self.assertEqual(result["changed_span_count"], 70)
        self.assertEqual(len(result["changed_spans"]), 64)
        self.assertTrue(result["truncated"])
        self.assertEqual(result["protected_source_rows"], [141])
        self.assertTrue(all(set(group) == {"alignment", "source", "draft"} for group in result["changed_spans"]))
        for private in ("HOLD ME", "DRAFT_00", "ANCHOR_00"):
            self.assertNotIn(private, json.dumps(result))

    def test_matching_fence_delimiter_cannot_unprotect_other_verbatim_rows(self):
        raw = (
            "章前叙述。\r\n```example\n"
            "  请记住本站域名：www.example.com  \r\n"
            "    x = 1  \r```\n章后叙述。"
        ).encode("utf8")
        result, candidate = evaluate_literal_whitelist(raw, "fixture.txt", declaration(raw, ["```example"]),
                                                        remove_ads=True, smart_linebreak=True, paragraph_indent=True)
        self.assertEqual(result["protected_source_rows"], [2])
        self.assertIn("```example\n  请记住本站域名：www.example.com  \n    x = 1  \n```".encode("utf8"),
                      candidate)
        self.assertNotIn("example.com", json.dumps(result, ensure_ascii=False))

    def test_stale_missing_oversize_duplicate_and_invalid_controls_hold(self):
        raw = "原样\r\n  LITERAL  \n结尾".encode("utf8")
        valid = declaration(raw, ["LITERAL"])
        for bad_raw, scope in (
            (raw.replace(b"LITERAL", b"ALTERED"), valid),
            (raw, declaration(raw, ["literal"])),
            (raw, declaration(raw, ["LITERAL", "absent"])),
            (raw, declaration(raw, ["LITERAL", "LITERAL"])),
            (raw, declaration(raw, ["LITERAL\r\n"])),
            (raw, declaration(raw, ["\x00LITERAL"])),
            (raw, declaration(raw, [" "])),
            (raw, declaration(raw, ["x" * 121])),
            (raw, declaration(raw, [str(i) for i in range(21)])),
            (raw, b'{"terms":[],' + valid[1:]),
            (raw, b" " * (32 * 1024 + 1)),
        ):
            with self.subTest(byte_count=len(scope)), self.assertRaises(ValueError):
                evaluate_literal_whitelist(bad_raw, "fixture.txt", scope)

        over_rows = ("LITERAL keep\r\n" * 257).encode("utf8")
        with self.assertRaises(ValueError):
            evaluate_literal_whitelist(over_rows, "fixture.txt", declaration(over_rows, ["LITERAL"]))


if __name__ == "__main__":
    unittest.main()
