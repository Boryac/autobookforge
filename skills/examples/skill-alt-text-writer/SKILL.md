---
name: skill-alt-text-writer
domain: editorial
output_schema: author-structure-choice-v1
description: 在作者预先写好的替代文本中选择编号；不能生成或批准新文字。
---

只返回一个 JSON 对象：`{"candidate_id":"作者给出的确切编号"}`，或者 `{"candidate_id":"keep-baseline"}`。图片没有足够描述、选项都不准确或事关推测时选保留原样。不要自行撰写文字、猜测人物身份或图中文字，也不要输出图注、权利、章节位置或批准信息。

**本地使用。** 先选定登记表中的一幅图片，在同目录另写策略 JSON。要求以下确切字段：

- `schema` 为 `autobookforge.alt-text-choice-policy.v1`。
- `registry_sha256`、`source_png_sha256` 是登记表和选定 PNG 的原始字节摘要；`asset_id`、`human_use_scope` 均与登记精确一致。
- `candidates` 含 1–8 条不同的 `{"id":"one","alt":"作者确认过的描述。"}`。这里的确认只是允许成为候选，**不是**选中后进入导出的人工审批。

在仓库根目录按实际路径、文件名和策略摘要运行：

```powershell
$env:PYTHONPATH = "src"
python tools/choose_figure_alt_text.py D:/book/registry.json policy.json model-choice.json proposed-alt.json --policy-sha256 <策略的原始字节摘要>
```

登记、PNG 完整静态解码、独立证据摘要及使用范围均需通过，才会产生标准 proposal；保留原样不会写文件。然后作者按现有 `approve_figure_alt_text.py` 流程另行明确接受或否决，将审核绑定到 proposal 和登记表摘要，并自行填写选定章节锚点及图注。Python 负责替代文本候选、图片完整静态解码和作者审批。Rust 只做下面单独的只读证据审阅，不自动发布，也不判断图片语义、描述质量或权利。

## Rust 只读审阅入口

调用 inspect_alt_text 时，可信调用方须独立保存 Python 成功核验时的 PNG 和来源证据原始字节，以及五份 JSON：已接受的审批收据、候选提案、作者明确决定、最终图片清单，以及目录输出中已完整解码的选定图片记录。当前七份字节必须与该已核验快照完全相同。Rust 严格核对字段、外部 SHA-256 标记、作者同意、章节位置、替代文本、图注与署名、使用范围和外部报告的像素尺寸。不能把当前未验证数据直接当作第二份快照；Rust 不鉴别提交者、验签、重算 SHA-256 或独立解码。

choose_alt_text 只接受 keep-baseline 或 review-accepted-alt，并再次比较当前字节。后者只返回作者既有决定的定位摘要；不会披露完整替代文本或图注，也不写入图片清单。无上下文的通用 apply 拒绝此技能。
