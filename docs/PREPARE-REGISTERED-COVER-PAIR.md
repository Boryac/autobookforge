# 用一张已登记的画生成两款封面候选

从[本地素材登记表](LOCAL-ASSET-REGISTRY.md)选一张 PNG，填写准确书名、作者、登记用途、图像与证据摘要。程序不会生成文案、出版品牌或 ISBN。

在登记表同目录创建 `cover-selection.json`，例如：

```json
{
  "schema": "autobookforge.registered-cover-pair.v1",
  "asset_id": "landscape",
  "scope": "本地封面校样",
  "source_sha256": "填入已登记 PNG 的准确摘要",
  "evidence_sha256": "填入已登记证据的准确摘要",
  "title": "山河手记",
  "author": "林青",
  "panel_crop": [0, 0, 896, 420],
  "width_mm": "81.28",
  "height_mm": "130.048",
  "target_ppi": 300
}
```

```powershell
$env:PYTHONPATH = "src"
python tools/prepare_registered_cover_pair.py .\work\registry.json cover-selection.json cover-proof
python tools/review_cover_candidates.py .\work\cover-proof\brief.json
```

- **完整插画版**在暖纸上居中放标题，完整嵌入原图，不裁掉画面，也不把小图放大。
- **通栏插画版**使用你明确指定的原图像素裁切，图板占封面上方全宽，标题和作者另排在深色下半部。坐标右、下不包含在裁切内；图框比例是 32:15，至少 480 像素宽，最多放大 2 倍；不会自动裁图或拉伸。
- 两张 PNG 为 960 × 1536，输出到全新目录；书名、作者及原图/证据摘要、原署名、准确裁切位置都在回执中。若原署名必须出现在画面上，不要直接采用这两个候选；当前仅在回执保留署名。
- 使用生成的 `brief.json` 接着走[人工封面审阅](REVIEW-COVER-CANDIDATES.md)。封面像素与规划尺寸只用于现有 PPI 检查，不证明图板原始分辨率、校色、出血、印厂标准、版权或出版获批。本工具不替换任何 EPUB 封面。
