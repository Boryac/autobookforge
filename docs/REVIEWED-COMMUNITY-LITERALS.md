# 社区字面清洗：预览后才准写新稿

先跑[社区规则预检](COMMUNITY-CLEANUP-RULE-PREFLIGHT.md)，并提供与原始规则字节绑定的来源与许可声明。这里只允许预检列为 `manual-review-only` 的纯字面规则；不运行正则、脚本或网址，不重设全局规则，不覆盖原稿。

```powershell
python tools/review_community_cleanup_literals.py preview book.txt rules.json inventory.json origin.json choices.json review.json
python tools/review_community_cleanup_literals.py apply book.txt rules.json inventory.json origin.json choices.json review.json decision.json candidate.txt
```

`choices.json` 包含 `schema: "autobookforge.community-literal-selection.v1"`、原稿 `source_sha256`、规则 `rules_sha256`、预检 `inventory_sha256` 和来源声明 `provenance_sha256`，再加入 `choices`（如 `[{"rule_id":"812","line":3}]`）与 `protected_lines`（额外禁止改动的 1 起算物理行，例如 `[2, 15]`，不需要时填 `[]`）。每次最多选择 8 个不同的物理行，字面匹配必须覆盖完整一行。只支持非空替换，不自动删行；封面首行、标题、版权/署名/引用、网址、代码围栏等也不会被这一流程处理。

核对 `review.json` 的前后文本后，另写 `decision.json`：`schema: "autobookforge.community-literal-decision.v1"`、`decision: "accept"`、本份预览的 `review_sha256` 和其中的 `output_sha256`。任何输入或审核内容变化都要重做预览。批准只写全新的 `candidate.txt`，保持原稿、BOM、未选行和换行不变；不用新稿即可撤回。此过程不验证许可证声明或构成出版审批。

### 涉及规则冲突或版本回退时

如果同一个字面模式存在不同替换，不能在不带收据的情况下选用冲突里的任何规则。不冲突的旧用法保持可用。先用[版本对比](LOCAL-COMMUNITY-RULE-VERSIONS.md)明确保留的规则，并独立保管本次正在使用的选择或回退收据。给 `choices.json` 加入该收据的 `version_receipt_sha256`（原稿 SHA-256 字段继续绑定本书），在 `preview` 和 `apply` 两个命令都加 `--version-receipt current-version.json`。工具用当前盘点重算冲突，只允许保留项；换版本、切回旧版或修改收据都需要重新确认本书的选择和预览。

没有服务端或全局“最新版本”登记。工具只认你独立保管并提供的当前收据；如果故意把旧收据当作当前收据，它无法知道别处已经回退。收据不是授权签名，也不会自动套用规则。
