# Legado 净化规则：来源与兼容性审查

**结论：两个入口是同一份 20 条规则，不是两套可叠加的规则。来源许可和 Python 运行兼容性均未通过；不得默认导入、启用或分发。** 此次仅在内存读取指定 JSON，观察字段和字符串特征；没有复制、执行、编译或写入第三方规则。

| 来源快照 | 实测字节与 SHA-256 | 时间和许可证据 |
| --- | --- | --- |
| [Tickmao Novel 固定快照的规则文件](https://github.com/tickmao/Novel/blob/5cf76ac47d1e9fd315f786f026ca8fc2997ed8b4/rules/legado/purify.json) | 38,445 B，`8376930db1e24acf8fe2a163cab475ddfa8be14143877bb6a34f7097c61b449f` | [仓库顶层 MIT](https://github.com/tickmao/Novel/blob/5cf76ac47d1e9fd315f786f026ca8fc2997ed8b4/LICENSE)；无法据此独立确认同一份第三方规则的原作者许可。 |
| [aoaostar 发布分支固定快照](https://github.com/aoaostar/legado/blob/2162f04a2633854d3a16e4c1c6a6349f9d54159c/sources/3f067eb2.json)；[乌云线上入口](https://legado.aoaostar.com/sources/3f067eb2.json) | 两入口字节相同：38,446 B，`408d7cf5b4c36a25a9e38633b5ccb188d720c39bd753b1470873465af94fa275` | 检查时 HTTP Last-Modified 为 2026-12-22 04:58:11 UTC；部署/同步时间不等于规则创作时间。[发布说明](https://github.com/aoaostar/legado/blob/2162f04a2633854d3a16e4c1c6a6349f9d54159c/README.md) 标作「乌云净化」；未核实规则作者或再分发许可。 |

两个来源解析后的列表按顺序完全相等，原始字节只差结尾空白。固定分支提交的补丁头日期分别为 Tickmao 2026-12-22 05:33:50 UTC 和 aoaostar 2026-12-22 04:57:07 UTC；两者都只是快照提交时间。GitHub 文件时间 API 检查时限流，没有把仓库更新时间、规则 ID 或 HTTP 时间当成文件版本时间。

## 文件契约与移植风险

- 顶层是 JSON 数组。所见每条都有字符串 `name`、`group`、`pattern`、`replacement`；整数 `id`、`order`；布尔值 `isEnabled`、`isRegex`、`scopeContent`、`scopeTitle`。这份列表未携带 `scope`、`excludeScope`、`scopeSource`、`timeoutMillisecond` 或 `previewText`，但 [Legado 当前实体](https://github.com/LegadoTeam/legado/blob/330e606c4d57e08adc056ff8ab7a4132c784da9a/app/src/main/java/io/legado/app/data/entities/ReplaceRule.kt) 有这些字段或编辑器数据，不应推断其他文件也相同。
- 所见 20 条都是正则：19 条标记启用，19 条仅正文、1 条仅标题；最长模式 2,539 个字符。静态观察到 4 条 `@js:` 替换、7 条美元分组替换、18 条含正向后顾、13 条含负向后顾的模式。计数可重叠，不代表已验证能运行。
- Legado 实体使用 Java `Pattern`；[gedoor/legado 旧发布说明](https://github.com/gedoor/legado/releases/tag/3.22.101421) 也明确 `@js:` 是可执行 JavaScript 替换，不是普通文本。Java 的后顾长度、命名组、标志作用域及 `$1` / `${name}` 替换引用，不能用 Python `re` 或全局字符串替换直接等价改写。Python 能编译也不表示无误删或不会严重卡顿。Legado 应用代码的 [GPLv3](https://github.com/LegadoTeam/legado/blob/330e606c4d57e08adc056ff8ab7a4132c784da9a/LICENSE) 不能替乌云规则提供许可。

## 建议落地

第一步只做本地规则清单预检：限制字节、条数和模式长度，拒绝重复 JSON 字段，固定来源摘要，不联网、不执行、所有外部条目默认禁用并标注不接受原因。JavaScript、正则替换模板、未知字段及来源匹配规则隔离，不静默丢弃或解释。接下来只用项目自有合成语料建立字面量试验：例如精确匹配单独一行的「【演示水印】」，验证同串出现在角色台词、正文段落或章节标题时不会被删除；先给出命中片段和前后对照，再由用户确认。对未来获许可的正则另设隔离试跑、超时和输出上限，不沿用阅读器导入状态，不做无人确认的全文覆盖。

## 正则方案评估（未采用）

[Java Matcher 的替换约定](https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/util/regex/Matcher.html#appendReplacement(java.lang.StringBuilder,java.lang.String))区分数字或命名捕获组与反斜杠转义，不能把规则的替换串直接当作可移植的纯字面文本。[Rust regex 的不受信输入说明](https://docs.rs/regex/latest/regex/#untrusted-input)指出它不支持后视等环视和反向引用；单次查找与反复查找的最坏开销也不同。即便后续评估封闭子集，也应同时限制模式长度、编译大小（`RegexBuilder::size_limit`）、受审行长度及数量，仅在明确选择的非空整行上做单次匹配，替换文字须由作者另行填写，并仍通过原生保护条件核验。本评估没有引入新引擎、导入这些规则或启用任何规则。
