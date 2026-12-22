# 给已有的本地 Reader 书库生成书系主页

先准备一个已审核的本地 Reader 站点，其 `index.html` 声明了同目录 `catalog.json` 的摘要。主页不会制作或合并书库；它只链接这个站点里实际存在、由作者明确选出的版本。

1. 用 `(Get-FileHash -Algorithm SHA256 .\reader\catalog.json).Hash.ToLowerInvariant()` 取当前书库摘要。
2. 作者为同一书系选定 1–12 部作品及各自的版本 ID，用明确数字写下希望显示的书系顺序。所有入选版本须同是试读或同是完整版。
3. 把摘要及所选 ID 写入清单，用现有站点目录生成新的 `series.html`。

```json
{
  "schema_version": 1,
  "catalog_sha256": "<本地书库文件摘要>",
  "series_id": "series-one",
  "scope": "trial",
  "works": [
    {"ordinal": 2, "work_id": "book-b", "edition_id": "preview"},
    {"ordinal": 1, "work_id": "book-a", "edition_id": "preview"}
  ]
}
```

```powershell
node tools/web-reader/package-series-home.mjs --root reader --manifest approved-series.json --out series.html
```

主页只展示所选书系、书名、作者、公开范围和同站阅读链接。按作者提供的序号排序，不猜测出版先后、书系归属或购买可用性。不会复制正文、其他版本、私人批注或统计；也不会覆盖旧主页、修改现有站点文件或上传。摘要仅核对确切书库字节与入口声明，不证明授权。
