import unittest

from autobookforge.core.boilerplate import AdConfig
from autobookforge.core.cleaner import clean_text


class CleanerNoticeTests(unittest.TestCase):
    def test_notices_and_prose_keep_original_link(self):
        retained = [
            "【版权】https://rights.example.org/policy",
            "ISBN 9781234567890 发行信息：https://archive.example.org/book",
            "All rights reserved. https://rights.example.org/",
            "来源：https://archive.example.org/plates",
            "CC BY 4.0 https://creativecommons.org/licenses/by/4.0/",
            "他手写了一句，后来又在信末补了一行「https://archive.example.org/books」给收信人。",
            "「www.example.org」",
            "He said: visit https://archive.example.org",
            "[Archive](https://archive.example.org/fig)",
        ]
        ads = ["更多精彩，「www.ads.example.com」", "【更多精彩】「www.example.com」", "QQ群：123456789 欢迎加入交流群",
               "久游书盟 http://www.9ubook.com"]
        text = "\n\n".join(retained + ads)
        cleaned, stats = clean_text(text, paragraph_indent=False, smart_linebreak=False, normalize_spaces=False)
        self.assertEqual(cleaned, "\n\n".join(retained))
        self.assertEqual(stats.ads_removed, len(ads))
        self.assertEqual(stats.inline_ads_stripped, 0)
        self.assertEqual(stats.meta_removed, 0)

    def test_protect_words_also_protect_inline_urls(self):
        original = "这是我放入清理白名单的例外正文链接示例 https://archive.example.org"
        cfg = AdConfig(protect_words=["清理白名单"])
        cleaned, stats = clean_text(original, ad_config=cfg, paragraph_indent=False)
        self.assertEqual(cleaned, original)
        self.assertEqual(stats.inline_ads_stripped, 0)
