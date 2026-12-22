# 批量登记已有本地插图

把准备使用的 PNG、人工留存的来源/授权记录、以及本次的 `intake.json` 放在同一个本地目录。这一步不下载素材、不复制文件；它一次检查 1–8 项，全部符合输入要求才生成新的登记表。

```json
{
  "schema": "autobookforge.local-asset-intake.v1",
  "assets": [
    {
      "asset_id": "archival-plate",
      "png": "archival-plate.png",
      "png_sha256": "实际 PNG 文件的 64 位小写摘要",
      "evidence": "source-record.txt",
      "evidence_sha256": "实际来源/权限记录文件的 64 位小写摘要",
      "source_label": "由你确认的素材名称与来源",
      "credit": "由你确认的署名文字",
      "human_use_scope": "仅用于这次电子样书"
    }
  ]
}
```

```powershell
python tools/prepare_local_asset_intake.py .\work\intake.json registry.json
python tools/catalog_registered_assets.py .\work\registry.json --use "仅用于这次电子样书"
```

每条必须是不同的图片，证据文件与图片分开。工具完整解码静态 PNG，并比较两个文件的 SHA-256；任一项缺失、损坏、换版或超出预算时不会创建结果。单图上限 8 MiB、1600 万像素；一批读取预算 32 MiB、解码预算 2400 万像素。用途按登记原文匹配，不会自动拓宽。

登记完成后可[批量摆放插图](PREPARE-REGISTERED-FIGURES.md)。开源图片仍应逐件核对署名、具体使用范围及证据，可参考[开放素材来源](OPEN-ASSET-SOURCES.md)。摘要核对只证明文件匹配记录，不能证明你拥有相关权利或已获出版批准。
