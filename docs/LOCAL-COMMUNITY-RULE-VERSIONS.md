# 社区规则版本：比较、人工处理冲突、记录回退

保留旧版和新版的规则 JSON、独立来源/许可声明、其各自的[离线盘点](COMMUNITY-CLEANUP-RULE-PREFLIGHT.md)。两版应声明同一来源并采用同一格式。不会自动去网上查更新，也不更改应用设置。

```powershell
python tools/manage_community_rule_versions.py compare old.json old-license.json old-inventory.json new.json new-license.json new-inventory.json comparison.json
python tools/manage_community_rule_versions.py select old.json old-license.json old-inventory.json new.json new-license.json new-inventory.json comparison.json decision.json selection.json
python tools/manage_community_rule_versions.py rollback old.json old-license.json old-inventory.json new.json new-license.json new-inventory.json comparison.json rollback-decision.json selection.json decision.json rolled-back.json
```

比较只对进入人工审核的字面规则列出新增、移除/暂停及变化，不展示任何书稿或规则表达式。相同字面匹配却有不同替换结果才是冲突；相同结果另外列为重复。报告给出冲突组合摘要、规则 ID、来源顺序，不按优先序猜测该选谁，也不分析任意正则、近似重叠或规则串联效果。

决定 JSON 需要 `schema: "autobookforge.local-rule-version-decision.v1"`、`comparison_sha256`、`target`（`candidate` 或 `baseline`）和 `conflict_choices`（冲突的 `pattern_sha256` → 明确选择的规则 ID；无冲突用 `{}`）。记录会注明所选库存摘要和排除的冲突规则。要回退，目标写 `baseline`，并提供从同一比较得到的确切新版选择与决定；只新写一份绑定旧版库存的回退记录，不删除或激活任何版本。

这些是离线审阅记录，不是配置、安装器或授权证明。继续用[逐行清洗审阅](REVIEWED-COMMUNITY-LITERALS.md)处理原稿。将独立保留的当前收据传给逐行工具，它会重算冲突、排除未选项，并把收据与确切书稿预览绑定；不会自动应用版本。不要把已撤回的旧收据当当前收据。
