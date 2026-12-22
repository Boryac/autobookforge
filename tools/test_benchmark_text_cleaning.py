import unittest
from benchmark_text_cleaning import AD, KEEP, REFLOW, evaluate_small, evaluate_long, long_source


class CleaningBenchmarkTest(unittest.TestCase):
    def test_report_accounts_for_every_independent_case(self):
        report = evaluate_small()
        self.assertEqual(set(report["ad_case_outcomes"]), set(AD))
        self.assertEqual(set(report["protected_case_outcomes"]), set(KEEP))
        self.assertEqual(set(report["reflow_exact_cases"]), set(REFLOW))
        self.assertTrue(report["reported_example_exact"])
        for key in ("quoted-nav", "copyright", "citation", "bare-archive-url", "code"):
            self.assertEqual(report["protected_case_outcomes"][key], "unchanged")
        self.assertTrue(report["reflow_exact_cases"]["title"])

    def test_bounded_generated_corpus_retains_original_and_is_idempotent(self):
        raw = long_source(20_000)
        self.assertGreaterEqual(len(raw), 20_000)
        self.assertLess(len(raw), 40_000)
        self.assertEqual(raw, long_source(20_000))
        report = evaluate_long(20_000)
        self.assertEqual(report["characters"], len(raw))
        self.assertTrue(report["source_unchanged"])
        self.assertTrue(report["idempotent"])
        self.assertTrue(report["second_run_digest_equal"])
        self.assertGreater(report["characters_per_second_untraced"], 0)
        self.assertGreater(report["peak_python_allocated_bytes"], 0)
