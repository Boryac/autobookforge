# 人工核准一条插图替代文字

[替代文字审阅技能包](../skills/examples/alt-text-review/SKILL.md) 只承接作者已明确给出的文字，不看图猜内容、不生成替代文字、不改图注。它是符合库内自定义结构的候选包，不是已注册的原生内置技能。本轮校对了包字段、案例与离线伴随工具；没有运行 Rust 注册器、调用模型或自动接管导出。

先准备[本地素材登记](LOCAL-ASSET-REGISTRY.md)和明确的来源证据。为已选 PNG 写 `proposal.json`：

```json
{
  "schema": "autobookforge.alt-text-proposal.v1",
  "asset_id": "author-plate",
  "source_png_sha256": "<登记中同一 PNG 的摘要>",
  "alt": "浅色纸面上有三条平行细线。"
}
```

作者人工核对图像、原用途、描述和图注。另存一份 `review.json`，填写**提案文件及素材登记文件的完整 SHA-256**：

```json
{
  "schema": "autobookforge.alt-text-author-review.v1",
  "decision": "accept",
  "proposal_sha256": "<proposal.json 完整文件摘要>",
  "registry_sha256": "<assets.json 完整文件摘要>",
  "human_use_scope": "local review only",
  "chapter_index": 0,
  "after_paragraph": "完整原稿段落。",
  "caption": "作者已核对的图注。"
}
```

如属于章首，用准确的 `chapter_title` 代替 `after_paragraph`，不要同时填写。如果不认可方案，填 `veto`，工具不会创建插图清单。使用范围要和登记的一致。替代文字最多 240 个字符，只接受单行纯文字；不悄悄清洗或替换。图注仍以作者的原样文字和登记署名为准。

```powershell
python tools/approve_figure_alt_text.py assets.json proposal.json review.json approved-figure.json
```

`approved-figure.json` 必须是素材登记旁的新文件。提案、登记、PNG 或证据摘要不一致会拒绝；已有文件不会被覆盖。成功仅生成现有 EPUB 导出器可接收的标准插图清单，不修改原图/书稿/提案，不发布，不代表权利确认或无障碍合规。导出后仍用[出版资产核验](PUBLISHER-ASSET-PREFLIGHT.md)比对包内精确插图、替代文字、署名和章节位置，并人工测试实际阅读器的辅助技术。工具无法证明替代文字真实描绘图片，只能证明作者核准的原样文字与确切素材、证据绑定。
