# 用一张联络表比对插图

如果需要挑选书里的插图，先在[登记表](LOCAL-ASSET-REGISTRY.md)中确认精确用途和证据。再在同目录写一份 `selection.json`，按想看的顺序选 2–8 项并填入各图的原始摘要：

```json
{
  "schema": "autobookforge.asset-contact-sheet-selection.v1",
  "scope": "仅用于这次校样",
  "assets": [
    {"asset_id": "plate-a", "png_sha256": "第一张原始 PNG 的 64 位摘要"},
    {"asset_id": "plate-b", "png_sha256": "第二张原始 PNG 的 64 位摘要"}
  ]
}
```

```powershell
python tools/prepare_asset_contact_sheet.py .\work\registry.json selection.json proof
```

新目录 `proof` 中有 `contact-sheet.png` 和 `receipt.json`。图框标出完整源图边界，预览按比例缩小，不裁切、不放大，透明区域以统一的浅灰底显示。每格标出源文件名、尺寸和摘要前缀；完整 SHA-256、作者署名、证据摘要、预览位置及源图边界随回执保留。请用原图检查细节，不要把联络表当作印刷原稿。

全部记录和 PNG 必须先通过检查；不同用途、过期证据、错误摘要或超出预算不会创建结果。不会修改原图或覆盖现有输出。PNG 没有进行印厂色彩管理；这份联络表只供人工视觉比对，不是印刷校色、版权审查或出版批准。
