# 离线阅读器打包工具

在项目根目录运行。只需现代 Node.js（已验证 v24，无 npm 依赖）；只处理明确传入的本地文件，不上传、不部署。输出必须是新路径。

## 生成试读

```powershell
node tools/web-reader/package.mjs --input book.json --out trial-reader --trial-chapters 1
python -m http.server 8765 --bind 127.0.0.1 --directory trial-reader
```

在浏览器打开本机 8765 端口。可加 `--last-chapter-paragraphs N` 限定末章段落；只有明确获准时才用 `--full` 完整打包。保留输出目录，不要把书稿和缓存一起分享。

## 汇总本地阅读统计

在阅读器页尾手动开启统计、预览计数并选择一个版本导出。统计默认关闭，既不自动上传，也不记录读者、账号或设备。编辑端只处理命令明确列出的报告，输出到新文件。

**v2：按原打包书库核对。** 仅限浏览器核验通过的纯文本打包版本。用生成打包页时的原始 `catalog.json`；不要传书稿、重新保存的 JSON 或另一版同名书库。即使作品和版本 ID 没变，文件字节不同也会拒绝。

```powershell
node tools/web-reader/aggregate-reading.mjs --catalog trial-reader/catalog.json --report bound-a.json --report bound-b.json --out counts-v2.json
```

**v1：按明确指定的 ID 范围汇总。** 手动导入、绘本或无法核验的版本只能导出 v1。以下示例使用默认试读书库 ID；自定义版本请换成实际 ID。

```powershell
node tools/web-reader/reading-scope.mjs --catalog trial-reader/catalog.json --work-id local-book --edition-id sample | Set-Content -Encoding utf8 scope.json
node tools/web-reader/aggregate-reading.mjs --scope scope.json --report report-a.json --report report-b.json --out counts-v1.json
```

可重复传入 `--report`，但不能混合 v1 与 v2，也不能同时传入 `--scope` 和 `--catalog`。一个章节的某项计数至少要有 5 份不同报告支持才会出现在结果中，少于门槛可得到空结果。v2 的 SHA-256 只用于核对书库文件，不证明报告真实；不同报告不等于不同读者，也不是匿名性保证。

## 其他本地操作

- `revision-delta.mjs --before old/catalog.json --after new/catalog.json --out update.json --trial`：生成与确切旧版本绑定的试读修订；完整版本须明确使用 `--full`。读者手动审核并切换。
  输入仅接受 8 MiB 以内且无重复字段的本地 UTF-8 JSON。输出将优先保留缩进；接近 Reader 的 8 MiB 导入上限时改为紧凑 JSON。若仍超限，则不写任何修订文件；请使用相同公开范围的完整新版书库，而不是截断内容。
- `package-picture-book.mjs --manifest book.json --timeline timeline.json --out picture-reader`：按明确列出的页、时间点、图像校验值打包。时间表包含 `schema_version:1`、`manifest_sha256`、`pages`；每页指定零起算 `page`、`asset_sha256`、`child_ms`，有成人面板时指定较晚的 `parent_ms`。只复制通过校验的所选 PNG，不自动播放、合成声音或生成原生 EPUB。
- `reading-scope.mjs --catalog trial-reader/catalog.json --work-id WORK --edition-id EDITION`：从明确选定的本地书库生成 `aggregate-reading.mjs` 所需的范围。默认仅输出到终端；可追加 `| Set-Content -Encoding utf8 scope.json` 保存。只输出作品、版本和章节 ID；同 ID 的不同书库内容不因此得到区分。

## 验证

```powershell
node --test web/reader/*.test.mjs tools/web-reader/*.test.mjs
```
