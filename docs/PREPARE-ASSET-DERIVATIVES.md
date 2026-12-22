# 从已核对的本地原图制作出版试排用 PNG

先确认你使用的是获准范围内的 PNG 或 JPEG。把原图和操作清单放在同一个本地目录。填写原文件的 SHA-256、明确裁切框和输出宽度；一次最多四张。不读取远程文件，不会改原图。

```json
{
  "schema": "autobookforge.asset-derivatives.v1",
  "assets": [
    {
      "source": "paper.jpg",
      "source_sha256": "替换为原始文件的 64 位小写摘要",
      "crop": [50, 80, 950, 480],
      "resize_width": 720,
      "output": "paper-detail.png"
    }
  ]
}
```

裁切坐标是原图像素的左上和右下位置（右下不含该像素）。此示例从 900 × 400 区域缩为 720 × 320；没让工具猜主体、裁切或比例。有旋转方向标签的照片须先确认方向、另存为新的正向文件，重新记录它的摘要。只接受明确选中的静态 PNG/JPEG；不放大，也不保留原图元数据。PNG 的透明区域会保留。

```powershell
python tools/prepare_asset_derivatives.py operations.json derived
```

`derived` 必须是清单旁一个尚不存在的新目录。工具先检查所有记录和原始字节，再写入全部派生图，最后生成 `receipt.json`，其中记录原文件和派生图的摘要、实际裁切坐标、输出像素尺寸和工具版本。任何一张检查失败都不会创建输出目录；若写盘过程意外中断，没有有效回执的目录不要用于发布。相同输入、操作和 Pillow 环境重复执行会生成相同图片字节。

上限：每个输入 8 MiB、长边 8192 像素、1200 万像素；整批输入 16 MiB、3200 万像素。单张派生图最多 4 MiB 和 400 万像素；整批派生图最多 12 MiB。

复用派生 PNG 时，把人工审核的出处和许可证据另存到新目录，用[本地素材登记](LOCAL-ASSET-REGISTRY.md)记录派生摘要、证据摘要、署名与具体用途，再生成 EPUB 图文清单。操作回执只证明选定文件和编辑操作，**不证明素材权限或出版批准**。


## 保留全图，按版位缩小

不想裁剪时，用 `"operation": "fit"` 与 `"fit_box": [宽, 高]`（每边 1–4096 像素），**替换** `crop` 和 `resize_width`，其余字段不变。例如：

```json
{
  "source": "illustration.png",
  "source_sha256": "替换为原始文件的 64 位小写摘要",
  "operation": "fit",
  "fit_box": [900, 1200],
  "output": "illustration-fit.png"
}
```

工具保留全幅、按原比例缩到框内，不拉伸、不补边，也不把较小的原图放大。透明区域保留，原文件不变。回执会保留所填尺寸框和实际输出尺寸；[登记工具](REGISTRY-FROM-DERIVATIVES.md)可按同一 Pillow 版本重新执行并核对输出字节。该尺寸是像素，不是纸书的毫米尺寸或印刷验收结果。
