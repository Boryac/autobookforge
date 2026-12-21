# 离线生成章内几何插图

适合需要一张低对比度插图、又不想引入外部素材的章节。`tidal-contour` 是分层起伏的砂色波纹；`ledger-weave` 是错落短竖线和横线组成的灰绿格纹。两者图案结构不同，不只是换色。插图里不嵌文字，不铺在正文后面。

## 生成 PNG

已安装项目依赖后，在仓库根目录运行：

```text
python -B tools/make_chapter_texture.py tidal-contour tidal-contour.png
python -B tools/make_chapter_texture.py ledger-weave ledger-weave.png
```

命令生成 900 × 420 像素的静态 PNG，终端输出精确 SHA-256；不会覆盖已有文件。图案由本地代码绘制，不读取外部图片、字体或网络资源。

## 放在指定段落之后

把清单与 PNG 放在同一目录。示例中的摘要要换成生成命令输出的值；段落文字须在指定章中唯一。章节编号从 0 开始。

```json
{
  "chapter_index": 0,
  "after_paragraph": "交接完成。",
  "png": "tidal-contour.png",
  "sha256": "<替换为刚生成的 PNG 的 SHA-256>",
  "alt": "砂色的细波纹分层展开",
  "caption": "图一：潮线几何纹理"
}
```

例如把清单保存为 `figure.json`，然后用既有 EPUB 导出选项：

```text
python -m autobookforge.cli convert manuscript.txt --format epub --inline-figure figure.json
```

章内插图功能每次导出选择一张图。示例的替代文本和图注描述图形；请按你的章节内容改写，不要把开源来源、许可或署名自动写入。

## 如何复核

两个样书均通过实际清单加载与 EPUB 生成。解包验证图像字节和所选 PNG 完全一致，替代文本和图注留在 XHTML，插图有 216 像素的无 CSS 宽度回退，没有固定高度。调色测试只衡量图内色阶是否克制，不是正文对比度、WCAG、读器或印刷验收。
