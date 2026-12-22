# 按书稿和版本限定清洗规则

创作多本书时，可以为同一套社区规则给不同书稿各写一份本地审阅预设。预设不启用规则、不修改清洗配置。`book` 是你为这份书稿填写的标签，`site` 和 `category` 可选，也是你手动填写的标签，不猜测来源网址、书类或规则优先级。

```powershell
python tools/prepare_community_rule_profile.py book.txt rules.json inventory.json origin.json current-version.json profile.json choices.json selection.json
python tools/review_community_cleanup_literals.py preview book.txt rules.json inventory.json origin.json selection.json review.json --version-receipt current-version.json --profile profile.json
python tools/review_community_cleanup_literals.py apply book.txt rules.json inventory.json origin.json selection.json review.json author.json candidate.txt --version-receipt current-version.json --profile profile.json
```

`profile.json` 需要 `schema: "autobookforge.local-community-book-profile.v1"`、`book`、可选 `site` / `category`、`source_sha256`、`rules_sha256`、`inventory_sha256`、`provenance_sha256` 和 `version_receipt_sha256`，以及下列三项：

- `rule_priority`：按你偏好的顺序列出最多 32 个已通过资格盘点、未被当前版本排除的规则 ID。这个顺序只用于审阅，不自动选择候选或替你裁决冲突。
- `protected_lines`：从 1 起算的物理行号。未选的行本来也不会被修改。
- `protected_words`：最多 32 个需保护的普通字面词。它们不被当作正则；匹配所在行全保护，含保护词的候选替换也拒绝。

`choices.json` 使用 `schema: "autobookforge.local-community-profile-choice.v1"`，另写 `choices`（例：`[{"rule_id":"2","line":3}]`），每条都要手动指定。工具只生成现有逐行审核的选择文件。之后仍要核对预览，再[另行接受精确候选](REVIEWED-COMMUNITY-LITERALS.md)。预览和生成新副本时都会重新核对当前预设、版本和确切书稿；书稿字节、标签或保护策略变化后请重新准备选择。请独立保管并主动指定当前版本收据，工具没有中央“最新版本”登记，不会自动应用、发布或覆盖原稿。
