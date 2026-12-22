# 社区清洗规则：先盘点，再人工选用

只读取你明确指定的本地 JSON，生成一份新报告。不联网、不安装、不并入内置规则、不运行正则或脚本，也不读取或改写书稿。原始 JSON 全文件 SHA-256（包含 BOM 和换行）和每条原始序号使报告可供独立核对；报告不会复制规则表达式或脚本。

```powershell
python tools/preflight_community_cleanup_rules.py rules.json review.json --format legado
python tools/preflight_community_cleanup_rules.py rules.json review-with-source.json --format legado --provenance source-license.json
```

`legado` 按 [上游 ReplaceRule 字段模型](https://github.com/LegadoTeam/legado/blob/master/app/src/main/java/io/legado/app/data/entities/ReplaceRule.kt) 读取裸规则数组，保留规则 ID、名称、分组、源启用状态、顺序和明确作用位置。大整数 ID 以十进制文本保留，避免报告被其他 JSON 程序读取后丢精度。`python-rules` 盘点已有 AutoBookForge `literal`、`regex` 数组，使用数组中的稳定序号。没有自动格式猜测；输入最多 1 MiB、512 条。

纯正文、无额外范围、单行的普通字面替换最多进入人工候选，哪怕源文件标记为启用，本地也始终关闭。Java/Python 正则、替换模板、脚本、URL/资源、标题或来源范围、未知字段及重复 ID 被隔离。规则淘汰原因并列记录。无需也不应把其他项目仓库的许可证当作其同步规则内容的授权。

如需记录来源，单独提供含 `schema: "autobookforge.cleanup-rule-provenance.v1"`、`source`、`license`、`rules_sha256` 的 JSON。来源和许可仅按声明记录、不作权利认证；缺少声明就保持待核对。任何后续选用仍应先逐条对当前书稿预览，再单独批准并输出新副本；本报告不是可执行配置，保留原稿可随时撤回这一步的选择。
