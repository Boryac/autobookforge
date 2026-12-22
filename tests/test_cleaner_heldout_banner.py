import unittest
from unittest.mock import patch

from autobookforge.core import boilerplate as bp
from autobookforge.core.cleaner import prepare


class HeldOutDownloadBannerTest(unittest.TestCase):
    def test_exact_declared_banner_with_one_ordinary_address_only(self):
        cfg=bp.AdConfig()
        positives=(
            "广告：安装 APP，全文免费阅读 https://release.reader.test/app",
            "【广告：下载客户端，全文免费阅读 http://delivery.example.net/read】",
        )
        for line in positives:
            self.assertTrue(bp.looks_like_watermark(line,cfg),line)
        negatives=(
            "安装 APP 后才可以全文免费阅读 https://release.reader.test/app",
            "广告：安装 APP，全文免费阅读 https://release.reader.test/app，然后核对历史截屏。",
            "引文：广告：安装 APP，全文免费阅读 https://release.reader.test/app",
            "她读道：“广告：安装 APP，全文免费阅读 https://release.reader.test/app”",
            "第一章 广告：安装 APP，全文免费阅读 https://release.reader.test/app",
            "广告：安装 APP，全文免费阅读 https://release.reader.test/app https://elsewhere.test/",
            "广告：安装 APP，全文免费阅读 https://user@release.reader.test/app",
            "【演示污染·水印】演示站点自动添加：本行不是正文。",
        )
        for line in negatives:
            self.assertFalse(bp.looks_like_watermark(line,cfg),line)
            self.assertEqual(bp.strip_inline_watermarks(line,cfg),line)

    def test_combined_path_matches_compat_helpers_and_checks_protection_once(self):
        cfg=bp.AdConfig()
        lines=("上一章 下一章 返回目录","来源：https://library.example.org/source",
               "保留原句。（更多精彩请访问 www.example.com）",
               "普通字句，包含 study@example.org。","原稿末尾。",
               "广告：安装 APP，全文免费阅读 https://release.reader.test/app")
        for line in lines:
            expected_drop=bp.looks_like_watermark(line,cfg)
            expected=(expected_drop,line if expected_drop else bp.strip_inline_watermarks(line,cfg))
            self.assertEqual(bp.review_watermark_line(line,cfg),expected)
        with patch("autobookforge.core.boilerplate.is_protected_watermark_line",
                   wraps=bp.is_protected_watermark_line) as protected:
            result=prepare("\n".join(lines),meta=bp.BookMeta(),ad_config=cfg,
                           smart_linebreak=False,paragraph_indent=False,normalize_spaces=False)
        self.assertEqual(protected.call_count,len(lines))
        self.assertEqual(result.stats.ads_removed,2)
        self.assertEqual(result.stats.inline_ads_stripped,1)
        self.assertIn("来源：https://library.example.org/source",result.text)
        self.assertIn("普通字句，包含 study@example.org。",result.text)
