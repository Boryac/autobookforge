# 给 2–4 册书统一封面

先选定一套[封面结构](EDITORIAL-COVER-STYLES.md)：`folio` 是左排的大标题与留白，`plate` 是居中题签和下方原创几何图版。同一次只用一种；封面装饰、位置与颜色统一，书名、作者、卷标完全来自你的清单。卷标不自动补写，可以用「卷一」「附卷」等实际文字。

```json
{
  "schema": "autobookforge.series-cover.v1",
  "style": "plate",
  "books": [
    {"title": "湾口手记", "author": "林青", "volume_label": "卷一"},
    {"title": "北岸风中的\n观测笔记", "author": "林青", "volume_label": "卷二"},
    {"title": "雨后山径观察", "author": "林青", "volume_label": "卷三"}
  ]
}
```

把它保存为 UTF-8 的 `series.json`，从项目的 Python 环境运行：

```powershell
python tools/prepare_series_covers.py series.json series-covers
```

工具先测量所有题签，为每个文字位置选择能覆盖整套书稿字形的同一个本地字体，并按最长的一册确定共用字号，再渲染每册 800 × 1280 的 PNG。某一册的书名、作者或卷标放不下，不会只生成部分封面；缺失本地字形会报错，不用方框替代。可在书名内显式加换行。若书名太长，建议先由作者决定断行，不要牺牲整套字号。

新目录不会覆盖已有文件。编号文件仅按清单顺序命名，不会把文件编号当成卷标。最后写入的 `receipt.json` 记录实际文字、共用字号、画布和所有摘要。它不生成出版商、ISBN、营销文字，也不表示获准印行；定稿前请检查缩略显示和纸样。
