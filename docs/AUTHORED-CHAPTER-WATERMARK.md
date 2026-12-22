# 为章题配一张装饰性底纹

章题底纹只出现在一个指定章的标题区域，不铺到正文或整页。底纹不要含读者必须理解的文字或信息；章题、署名和正文均保留为真实文字，关闭样式时仍可读。艺术版权和出处应由作者单独查验。

以[开场图样稿](CHAPTER-OPENER-FIGURE.md)中的第一章为例。先用 `python tools/make_chapter_texture.py moon-gate watermark.png` 本地生成纹样，将命令返回的摘要填入同目录 UTF-8 版 `watermark.json`：

```json
{
  "chapter_index": 0,
  "chapter_title": "第一章 潮线",
  "png": "watermark.png",
  "sha256": "替换为图片的 64 位小写十六进制摘要",
  "credit": "作者自制月门纹样"
}
```

章号从 0 开始，章题按最终渲染的文字核对、且全文只可出现一个同名章题。只接受相邻的静态 PNG 与精确摘要，不接受作者填写 CSS、地址或网络素材。单张上限 4 MiB、长边 4096 像素，面积 800 万像素；清单上限 16 KiB。图片是装饰；署名仍显示。不把浏览器样张当成读器、印刷或版权审批。


只导出横排 EPUB，始终不与段后插图同用。默认单独使用；如需与原文结构或章首插图搭配，请用[整书组合清单](AUTHORED-COMPOSITION.md#同一本书加入章题底纹)。以样稿 `opening.txt` 和清单 `watermark.json` 导出：

```powershell
autobookforge convert opening.txt --format epub --chapter-watermark watermark.json --correct-level 0 --no-cover --font-embed none -o ./watermark-output
```

右侧的纹样只在章题区域出现，章题和署名写在不透明底面上。正文不叠图，并只在该章保留两侧留白。可另用 `field-specimen` 生成不同形状；换图时同时更新清单里的文件名和摘要。如果改了章题或用错了图片，导出会拒绝，不覆盖原 EPUB。


## 给同一本书的不同章节选不同底纹

准备两到四份上述单章记录，每章只选一张。把记录放在同一个集合清单中，PNG 和集合仍须相邻：

```json
{
  "schema": "autobookforge.chapter-watermarks.v1",
  "watermarks": [
    {"chapter_index": 0, "chapter_title": "第一章 潮线", "png": "moon.png", "sha256": "替换为 moon.png 的小写摘要", "credit": "作者自制月门纹样"},
    {"chapter_index": 1, "chapter_title": "第二章 归岸", "png": "field.png", "sha256": "替换为 field.png 的小写摘要", "credit": "作者自制折面标本纹样"}
  ]
}
```

仍使用 `--chapter-watermark`，改传集合清单。章号、章题、文件名和图片内容不能重复，包内编号只取决于章序，不受 JSON 记录顺序影响。集合压缩图片总量上限 10 MiB，解码总量上限 1800 万像素；单项限制不变。任一章题或图片不符都拒绝整个集合，不会只导出一部分。未选章节保持原样。

同一章需要章首插图时，必须在组合排版中[明确启用同章图像角色](AUTHORED-COMPOSITION.md#明确允许同章叠放两种图像角色)，并给两个角色使用不同的 PNG。未启用时仍须分章。

### 可选：细刻云纹

`engraved-cloud` 是原创程序生成的透明章首底纹。以不对称云头、回旋和少量刻线营造古典装帧感，留出左侧给正文；不是馆藏纹样复刻，也不是一种新增整书版式。按用途只放在少量卷首或换幕处。不用作承载信息的插图或盖在正文下。关闭 CSS 时不影响原有文字和顺序。

可在现有程序素材包清单中选 `engraved-cloud`，再用[已登记底纹编排](PREPARE-REGISTERED-WATERMARKS.md)放入对应章节。单独查看：`python tools/make_chapter_texture.py engraved-cloud preview.png`。

### 可选：阶梯扇形纹

`deco-fan` 用阶梯门框、放射折扇和小菱形构成章首装饰，适合城市建筑史、近代题材小说或展览读本的章节过渡。它和细刻云纹结构不同，不是换色版本；仅限右侧装饰，深色模式下可以很淡，关闭装饰时没有信息损失。与其他内置水印一样选择、登记、绑定章节即可，不代表新增整书版式。
