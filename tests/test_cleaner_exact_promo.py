import unittest
from types import SimpleNamespace
from pathlib import Path
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.boilerplate import AdConfig, looks_like_watermark, strip_inline_watermarks
from autobookforge.core.cleaner import prepare
from autobookforge.core.splitter import split_chapters
from autobookforge.llm.tasks import ad_filter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class ExactWebScrapeCleaningTest(unittest.TestCase):
    DROPS = (
        "上一章 下一章 返回目录",
        "【上一页｜返回目录｜下一页】",
        "上一章返回目录下一章",
        "返回目录",
        "更多精彩请访问 ｗｗｗ．example．com",
        "更多精彩 http://ads.example.org",
        "请收藏本站：example[.]com",
        "本站最新网址：example (dot) com",
        "本书首发域名：example点com",
        "QQ群：123456789 欢迎加入交流",
        "欢迎加入微信交流群：book_club_7",
        "扫码关注微信公众号：river_archive",
        "【TXT下载器 www.example.com 免费阅读 最新章节】",
        "上一章 | 目录 | 下一章",
        "【上一章】【下一章】【返回目录】",
        "本章未完，点击下一页继续阅读",
        "QQ群：123456789 欢迎加入交流群",
        "关注公众号：FictionUpdates 获取最新章节",
        "加微信：NovelPush123 获取最新章节",
        "扫码关注公众号，获取最新章节",
        "下载 APP，全文免费阅读",
        "请收藏本站 w w w．fiction．example．com",
        "更多精彩，「www.ads.example.com」",
        "【更多精彩】「www.example.com」",
    )
    KEEPS = (
        "第一章 返回目录",
        "第二章 免费阅读最新章节",
        "她说：“上一章 下一章 返回目录只是界面文字。”",
        "“扫码关注微信公众号：river_archive”",
        "他记下QQ群：123456789。",
        "编辑部的微信公众号：river_archive",
        "项目主页 https://example.com",
        "https://example.com/archive",
        "原文网址：example[.]com",
        "参考文献：A. Reader, https://example.com/archive",
        "学校网址 example (dot) com",
        "请访问 https://example.com 以查证引文。",
        "更多精彩请访问 www.example.com，但她随后补充了一句。",
        "这里地址是 study@example.com。",
        "他为了找最新章节，去了笔趣阁。",
        "上一章讲的是渡河，下一章开始回信。",
        "【编者按】返回目录不等于删除注释。",
        "下一章",
        "目录 下一章",
        "她记得前页有“本章未完，点击下一页继续阅读”的提示。",
        "联系地址：w w w．fiction．example．com",
        "这是借来的广告语：「www.example.com」。",
        "讨论下载 APP，全文免费阅读的商业模式。",
        "更多精彩，「www.example.com」，这是被引用的宣传语。",
    )

    def test_classifier_only_removes_whole_real_ui_or_promo_envelopes(self):
        cfg=AdConfig()
        for s in self.DROPS:
            with self.subTest(removes=s):
                self.assertTrue(looks_like_watermark(s,cfg))
        for s in self.KEEPS:
            with self.subTest(protects=s):
                self.assertFalse(looks_like_watermark(s,cfg))
                self.assertEqual(strip_inline_watermarks(s,cfg),s)
        self.assertEqual(strip_inline_watermarks("保留这一段。（更多精彩请访问 www.example.com）",cfg),"保留这一段。")
        self.assertEqual(strip_inline_watermarks("她解释了网址（https://example.com）。",cfg),
                         "她解释了网址（https://example.com）。")

    def test_pipeline_keeps_navigation_and_section_boundaries_without_touching_meaning(self):
        kept=("第一章 返回目录","前段没有句号","下一段独立。","第二章 免费阅读最新章节",
              "“扫码关注微信公众号：river_archive”","参考文献：A. Reader, https://example.com/archive")
        source="\r\n".join((kept[0],kept[1],self.DROPS[0],kept[2],"",*self.DROPS[4:],
                            kept[3],kept[4],kept[5]))
        result=prepare(source,filename="sample.txt",paragraph_indent=False)
        self.assertIn("前段没有句号\n\n下一段独立。",result.text)
        self.assertIn(kept[4]+"\n"+kept[5],result.text)
        book=split_chapters(result.text,book_title="Sample")
        self.assertEqual([chapter.title for chapter in book.chapters],[kept[0],kept[3]])
        self.assertEqual(result.stats.ads_removed,1+len(self.DROPS[4:]))
        self.assertEqual(result.stats.inline_ads_stripped,0)
        off=prepare(source,filename="sample.txt",paragraph_indent=False,smart_linebreak=False,remove_ads=False)
        self.assertIn(self.DROPS[0],off.text)
        self.assertEqual(off.stats.ads_removed,0)

    def test_explicit_verbatim_source_and_custom_protection_take_priority(self):
        raw="正文片段。\n更多精彩请访问 www.example.com\n段落完。"
        result=prepare(raw,smart_linebreak=False,paragraph_indent=False,preserve_exact_rows=frozenset({1}))
        self.assertIn("更多精彩请访问 www.example.com",result.text)
        cfg=AdConfig(protect_words=["river_archive"])
        self.assertFalse(looks_like_watermark("扫码关注微信公众号：river_archive",cfg))

    def test_fenced_authored_example_retains_navigation_and_spacing(self):
        snippet="\n".join(("```text","    上一章 下一章 返回目录","",
                           "更多精彩请访问 www.example.com","```"))
        text="第一章 原文示例\n"+snippet+"\n上一章 下一章 返回目录\n正文结束。"
        out=prepare(text,paragraph_indent=True)
        self.assertIn(snippet,out.text)
        self.assertEqual(out.text.count("上一章 下一章 返回目录"),1)
        self.assertEqual(out.stats.ads_removed,1)

    def test_optional_filter_preserves_code_and_never_dispatches_quoted_source(self):
        class Stub:
            available=True
            settings=SimpleNamespace(budget="balanced",max_tokens=1600,task_on=lambda _:True)
            def __init__(self):
                self.calls=[]
            def chat_json(self, _task, prompt, **_kwargs):
                self.calls.append(prompt)
                return {"lines":[{"id":i,"action":"drop"} for i in range(20)]}

        content=("TOKEN-A", "```text", "上一章 下一章 返回目录", "CODE-PRIVATE www.example.org", "```",
                 "TOKEN-B","上一章 下一章 返回目录","下段正文。","编辑说：“参考 https://example.org/PRIVATE”",
                 "[原始链接](https://example.org/PRIVATE)", "https://example.org/PRIVATE")
        raw="\r\n".join(content)
        client=Stub()
        result,output=ad_filter.filter_text(client,raw)
        self.assertEqual(result.data["rule_dropped"],1)
        self.assertEqual(result.data["llm_dropped"],0)
        self.assertEqual(result.items_sent,2)
        self.assertEqual(output.count("上一章 下一章 返回目录"),1)
        self.assertIn("TOKEN-B\r\n\n下段正文。",output)
        self.assertNotIn("PRIVATE","".join(client.calls))
        self.assertEqual(ad_filter.suspicious_lines(raw),[(0,"TOKEN-A"),(5,"TOKEN-B")])
        self.assertEqual(ad_filter.preview(raw)["rule_dropped"],1)

    def test_real_offline_epub_drops_only_scaffolding_and_preserves_authored_rows(self):
        rows=("第一章 返回目录", "他记下QQ群：123456789。", "参考文献：A. Reader, https://example.com/archive",
              "上一章 下一章 返回目录", "本站最新网址：example (dot) com",
              "第二章 免费阅读最新章节", "这里地址是 study@example.com。", "扫码关注微信公众号：river_archive",
              "“扫码关注微信公众号：river_archive”", "在此收笔。")
        raw="\n\n".join(rows).encode()
        with TemporaryDirectory() as directory:
            root=Path(directory)
            source=root/"sample.txt"; source.write_bytes(raw)
            result=AutoBookPipeline(cache_dir=str(root/"cache")).run(str(source),PipelineOptions(
                output_dir=str(root/"out"), formats=["epub"], title="Synthetic scaffold",
                llm=False,correct_level=0,font_embed="none",cover=False,use_cache=False))
            self.assertTrue(result.success,result.message)
            with ZipFile(result.output_files["epub"]) as archive:
                first=ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                second=ET.fromstring(archive.read("EPUB/chap_0001.xhtml"))
            words=["".join(page.itertext()) for page in (first,second)]
            self.assertIn("第一章",words[0])
            self.assertIn("返回目录",words[0])
            self.assertIn("他记下QQ群：123456789。",words[0])
            self.assertIn("https://example.com/archive",words[0])
            self.assertNotIn(rows[3],words[0])
            self.assertNotIn(rows[4],words[0])
            self.assertIn("study@example.com",words[1])
            self.assertIn("“扫码关注微信公众号：river_archive”",words[1])
            self.assertEqual(words[1].count("river_archive"),1)
            self.assertEqual(source.read_bytes(),raw)
