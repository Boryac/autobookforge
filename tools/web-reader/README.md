# 离线阅读器打包工具

在项目根目录运行。只需现代 Node.js（已验证 v24，无 npm 依赖）；只处理明确传入的本地文件，不上传、不部署。输出必须是新路径。

## 生成试读

```powershell
node tools/web-reader/package.mjs --input book.json --out trial-reader --trial-chapters 1
python -m http.server 8765 --bind 127.0.0.1 --directory trial-reader
```

在浏览器打开本机 8765 端口。可加 `--last-chapter-paragraphs N` 限定末章段落；只有明确获准时才用 `--full` 完整打包。保留输出目录，不要把书稿和缓存一起分享。

## 其他本地操作

- `revision-delta.mjs --before old/catalog.json --after new/catalog.json --out update.json --trial`：生成与确切旧版本绑定的试读修订；完整版本须明确使用 `--full`。读者手动审核并切换。
- `package-picture-book.mjs --manifest book.json --timeline timeline.json --out picture-reader`：按明确列出的页、时间点、图像校验值打包。时间表包含 `schema_version:1`、`manifest_sha256`、`pages`；每页指定零起算 `page`、`asset_sha256`、`child_ms`，有成人面板时指定较晚的 `parent_ms`。只复制通过校验的所选 PNG，不自动播放、合成声音或生成原生 EPUB。
- `reading-scope.mjs --catalog trial-reader/catalog.json --work-id WORK --edition-id EDITION`：从明确选定的本地书库生成 `aggregate-reading.mjs` 所需的范围。默认仅输出到终端；可追加 `| Set-Content -Encoding utf8 scope.json` 保存。只输出作品、版本和章节 ID；同 ID 的不同书库内容不因此得到区分。
- `aggregate-reading.mjs --scope scope.json --report report-a.json --report report-b.json --out counts.json --minimum 5`：汇总手工选择的本地计数报告；报告数不等于人数，也不构成匿名性保证。

## 验证

```powershell
node --test web/reader/*.test.mjs tools/web-reader/*.test.mjs
```
