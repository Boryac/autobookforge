# 创建本地作者书架页

1. 用 Reader 打包器分别导出要展示的试读或全书。把已审核、可展示的包目录放在同一个本地站点目录中。每个包保留自己的 `index.html` 和 `catalog.json`。
2. 对每个包的 `catalog.json` 运行 `(Get-FileHash -Algorithm SHA256 .\site\book-one\catalog.json).Hash.ToLowerInvariant()`，并把结果填入作者主页清单。只选 2–6 个包。
3. 在原站点目录中创建一个新的作者页面，不需要重新打包作品。

```json
{
  "schema_version": 1,
  "author": "作者笔名",
  "works": [
    {"folder": "book-one", "catalog_sha256": "<包 one 的摘要>"},
    {"folder": "book-two", "catalog_sha256": "<包 two 的摘要>"}
  ]
}
```

```powershell
node tools/web-reader/package-author-home.mjs --root site --manifest author-home.json --out author.html
```

本地访问原站点时打开 `author.html`，可选择跳往已打包的作品。主页只列作者名、书名、试读或完整版，以及同站的 Reader 链接。正文、章节名、作者注释、简介和外链不会复制。打包器不修改原包、不覆盖旧主页、也不会上传。摘要用于核对目录内容和站点入口是否匹配，不证明作者身份或作品授权。
