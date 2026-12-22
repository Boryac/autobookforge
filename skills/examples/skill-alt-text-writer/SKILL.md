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

登记、PNG 完整静态解码、独立证据摘要及使用范围均需通过，才会产生标准 proposal；保留原样不会写文件。然后作者按现有 `approve_figure_alt_text.py` 流程另行明确接受或否决，将审核绑定到 proposal 和登记表摘要，并自行填写选定章节锚点及图注。此 Skill 只提供本地 Python 选择层，不是 Rust 运行时注册、自动发布、图片语义验证或权利证明。
