# 检查自写的本地 JSON / YAML 清洗配置

改完配置时先检查这份确切文件，不会运行清洗、不加载默认配置、不把它复制到应用，也不会自动启用。配置无效会明确失败，不作静默回退。

```powershell
python tools/validate_local_cleanup_config.py my-cleanup.yaml
python tools/validate_local_cleanup_config.py my-cleanup.json --report checked-config.json
```

支持 UTF-8（含可选 BOM）JSON 和 YAML 单文档，最多 64 KiB。配置只有五个已知字段：`site_names`（站名）、`promo_fragments`（推广短语）、`ad_keywords`（推广相关词）、`protect_words`（保护词）及 `extra_patterns`（额外正则）。每项必须是明确的字符串列表，可为空；省略字段会单独列出，不会填入默认值。总计最多 256 项；普通列表每项最多 160 字符、每组最多 128 项；额外正则最多 32 条、每条最多 200 字符。YAML 中如 `true`、`on`、日期或纯数字若只作为文字，应显式用引号。

严格拒绝未知字段、重复键或值、类型错误、嵌套对象、多个 YAML 文档、指令、显式标签、锚点和别名。YAML 由项目已有的 [PyYAML](https://pyyaml.org/) 依赖（MIT）解析成有限数据节点，不运行构造器。报告只记录文件摘要和各字段计数，不回显值。

`extra_patterns` 只盘点、不编译、不执行，即便配置通过结构校验也不表示这些表达式安全或合适。对自己明确编写的表达式，另走[限时正则预览](AUTHORED-REGEX-CLEANUP-PREVIEW.md)及人工确认流程；不把社区正则当作本地受信输入。此工具不会改变旧配置的运行行为。
