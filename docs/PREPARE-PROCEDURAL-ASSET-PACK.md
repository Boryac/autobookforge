# 把原创程序插图做成本地素材包

在本地写一份 `pack.json`，给每项选择一个现有预设，填写不同的 ASCII 编号、你自己的标签，以及这次实际用途。例如：

```json
{
  "schema": "autobookforge.procedural-asset-pack.v1",
  "scope": "用于这次离线样书",
  "assets": [
    {"asset_id": "leaves", "preset": "botanical-engraving", "label": "山野卷首"},
    {"asset_id": "river", "preset": "river-mist-landscape", "label": "河岸卷首"},
    {"asset_id": "dusk", "preset": "dusk-flight", "label": "暮色章节背景"}
  ]
}
```

```powershell
python tools/prepare_procedural_asset_pack.py .\work\pack.json materials
python tools/catalog_registered_assets.py .\work\materials\registry.json --use "用于这次离线样书"
```

一次生成 2–6 个不同预设，最多 300 万像素、2 MiB。工具在全批生成校验后创建一个新目录，不覆盖已有目录，不复制或下载外部素材。每张 PNG 都有独立的 `*.source.json`，记录生成器、预设、实际摘要、程序来源和本次用途。统一的工具署名不会识别或声明作者身份，也不构成法律许可或出版批准。

- 把卷首图或段后插图放进同一本 EPUB，参见[批量摆放登记插图](PREPARE-REGISTERED-FIGURES.md)。
- `dusk-flight`、`linen-swatch`、`ink-edge` 是透明装饰，请用[章首底纹清单](AUTHORED-CHAPTER-WATERMARK.md)摆放，不要当作有内容的正文插图。
- 在发给他人前，先确认出版范围、所需署名、素材适用性与实际输出效果。如果写盘中断，没有 registry.json 的半成品目录不要用于交付。
