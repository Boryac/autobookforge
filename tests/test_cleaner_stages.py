import unittest

from autobookforge.core.cleaner import prepare


class CleanerStageTests(unittest.TestCase):
    def test_fused_stages_preserve_heading_offset_blanks_and_merge_counts(self):
        source = "\r\n\r\n\u7b2c\u4e00\u7ae0 test\r\n\r\n\u5c1a\u672a\u7ed3\u675f\r\n\u800c\u540e\u843d\u5e55\u3002\r\n\r\n\r\nTail.\n"
        for smart in (False, True):
            with self.subTest(smart=smart):
                out = prepare(source, smart_linebreak=smart, paragraph_indent=False)
                between = "" if smart else "\n"
                self.assertEqual(out.text, "\u7b2c\u4e00\u7ae0 test\n\n\u5c1a\u672a\u7ed3\u675f" + between + "\u800c\u540e\u843d\u5e55\u3002\n\nTail.")
                self.assertEqual(out.heading_lines, [0])
                self.assertEqual(out.stats.lines_in, 10)
                self.assertEqual(out.stats.lines_out, 3 if smart else 4)
                self.assertEqual(out.stats.lines_merged, int(smart))
                self.assertEqual(out.stats.blanks_collapsed, 3)
