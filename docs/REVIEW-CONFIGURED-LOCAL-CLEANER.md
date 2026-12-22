# 用明确的本地字面配置审阅生产清洗候选

这条路径调用实际生产清洗器，但只对你指定的确切书稿试跑。原稿和配置都必须带上独立核对的 SHA-256；不会读取用户默认配置、改变应用设置，或覆盖原稿。

```powershell
python tools/review_configured_cleaner.py preview book.txt local.yaml --source-sha256 <原稿SHA-256> --config-sha256 <配置SHA-256> review.json --draft-preview unapproved.txt
python tools/review_configured_cleaner.py apply book.txt local.yaml --source-sha256 <原稿SHA-256> --config-sha256 <配置SHA-256> review.json decision.json candidate.txt
```

先用[严格配置校验](VALIDATE-LOCAL-CLEANUP-CONFIG.md)检查 JSON 或 YAML。这里四个字面名单必须明确写出：`site_names`、`promo_fragments`、`ad_keywords`、`protect_words`；不需要的可填 `[]`。`extra_patterns` 仅可省略或留空，只要有内容就拒绝。不会抛弃后悄悄继续，也不会运行这些正则。受控正则仍走[自写正则限时预览](AUTHORED-REGEX-CLEANUP-PREVIEW.md)。

报告列出确切配置摘要、生产清洗统计、修改区间和候选摘要。命令默认只写报告；`--draft-preview` 可选，另存的 TXT 仍未经批准。清洗器仍会做其基础文本处理（例如换行规范化及已知元数据处理）；请按报告核对候选，不把所有差异都归因到你自填的站名。

确认后另外准备 `decision.json`：`schema: "autobookforge.configured-cleaner-decision.v1"`、`decision: "accept"`、`source_sha256`、`config_sha256`、`review_sha256` 及报告里的 `draft_sha256`。应用时会重跑并核对完全相同的报告；变更、未显示完整差异、有额外正则或拒绝决定，均不写候选。仅写不存在的新 TXT；普通 CLI/Web 清洗和旧 YAML 默认行为未改变。
