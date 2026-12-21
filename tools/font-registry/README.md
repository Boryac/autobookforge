# AutoBookForge 字体目录与离线验收

`catalog.json` 对齐 PRD v2.0 §5.3 的 35 个计划字族。**Builtin / Sync 是计划，不代表本仓库已随附字体。** 上游地址是 PRD 提示，不是已审核发布地址。原有 `configs/fonts.yaml` 只供布局角色与 Python 字体扫描使用；本目录不改变构建、系统字体或嵌入行为。

## 查看当前状态

```powershell
node tools/font-registry/verify.mjs --root assets/fonts
node tools/font-registry/verify.mjs --root assets/fonts --manifest staged-manifest.json --require builtin
```

- `staged`（默认）检查已声明的字族；空清单时按 0 项已验证报告，不代表具备任何字体。
- `builtin` 还要求所有计划 Builtin 字族；`all` 要求 35 个字族。检查失败时 JSON 仍输出，退出码为 2；命令或清单语法错误为 1。
- 检查只读显式路径，不搜索系统字体、个人目录或在线资源。报告顺序稳定，不含机器绝对路径或时间戳。
- 每个待验收字族记录 `id`、准确 HTTPS `source`、固定发布 `revision`，及 `files: [{path, sha256}]` 和 `license: {identifier, path, sha256}`。路径相对于明确指定的 staging root，使用正斜杠；不会跟随符号链接或目录联接。每个字体路径要明确列出，不能只写文件夹。许可证名称和 SHA-256 都不可用占位符代替。
- `verified_local_bytes` = 字体格式头和文件 SHA-256 匹配，且声明的许可证文件可读、SHA-256 匹配。它**不代表**字族/字重、字形覆盖、可嵌入性、许可范围或上游真实性已经核验。

## 正式同步前

由维护者从官方发布位置获取具体版本，先核对项目、发布标签或提交，以及该文件适用的 OFL 或其他协议、再分发与嵌入条件。保留适用许可证原文和署名材料，记录明确来源和版本；由独立可信发布记录或人工审阅获取预期摘要，而不是让工具自动信任用户刚下载的文件。然后在专门的本地 staging 目录运行检查，再做字族/字重、字形覆盖、EPUB 字体嵌入及真实阅读器测试。PRD 中含糊、改名或无法确认的条目应先纠正出处，不能当作已可用。此工具不下载、不打包、不发布。

运行测试：`node tools/font-registry/test.mjs`（只使用合成文件）。
