# 论文页：在文集内保留原稿的论文卷首

先在每篇论文的正文开头写好题名、署名、摘要和可选关键词，再写正文。每项独占一行，项间可以留空行。外层章节标题单独承担目录导航，请用区别于论文题名的章节标题，例如「第一章 水文资料」。

```text
第一章 水文资料
河口水位的季节比较
林宁
以作者实地记录的三个季度作对照。
河口；水位；观测
这里开始是论文正文。
```

清单中的字段必须原样取自对应章节，不删字、不合并行，也不假定关键词分隔符。章节索引从 0 开始。一个 32 KiB 以内的 UTF-8 JSON 清单可声明全书顺序的 1–8 篇文章，每章至多一篇；没有关键词就省略字段。

```json
{
  "articles": [
    {
      "chapter_index": 0,
      "heading": "河口水位的季节比较",
      "byline": "林宁",
      "abstract": "以作者实地记录的三个季度作对照。",
      "keywords": "河口；水位；观测"
    }
  ]
}
```

```sh
abf convert "papers.txt" --format epub --style researchfolio --authored-research-folio "papers.json" --correct-level 0
```

只支持独立横排 EPUB，不与其他正文结构合用，且关闭纠错、LLM 和分节页饰。阅读先是题名及署名，再是摘要和作者已写的关键词；宽屏可把关键词置于摘要旁侧，窄屏、打印和无样式保持原有顺序。不会自动撰写摘要、填补作者、提取关键词，或根据单篇署名填写整本文集作者。版式是候选，未完成实机、印刷或出版验收。

## 在 Web 工作台使用

上传不超过 1 MiB 的 TXT，选择「论文页」和论文卷首 JSON。把纠错强度设为「关闭」，只勾选 EPUB。可以先点「检查选段（不导出）」：结果只报告核对篇数，不回显题名、署名、摘要或关键词。转换会重新核对当前原稿和清单，未通过不会创建转换任务。

## Follow-up actual browser projection

With the same exact authored two-article source, the revised font-relative
rails keep abstract and keywords side by side at nominal 778px normal text
(522px and 174px) but stack at 200% (both 701px) rather than squeezing
keywords into the prior 168px sidebar. The prose is start-aligned with a
12.8px nominal 320px/normal gutter per side, growing to 24px at 200%.
The CSS-off view always retains the actual title, byline, abstract and then
keywords in source order. The literary control stylesheet was unchanged.

All eight candidate conditions (nominal 320/778 × CSS on/off × normal/200%
text) and two normal CSS-on literary controls had zero horizontal overflow
and 35/35 sampled text nodes with visible geometry under Chromium
158.0.8127.108. Actual panel screenshots were inspected transiently.
Measured post-fix EPUB: 24,191 B,
SHA-256 b9223916fac9e0a2bbc4a8d6c0e917b106e0d61afec9e21fb2e68cca2f7804b4.
CSS source SHA-256 2df81fd6e8f278f3857ce961356e2aeac2ab65ca907022c34b75ac87a3f15bc9.
This is a sanitized browser projection, not target EPUB reader, page
pagination or physical-print approval.
