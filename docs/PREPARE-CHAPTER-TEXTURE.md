# 同时生成章节插图和 EPUB 清单

把下面这段合成样稿保存为 UTF-8 的 `book.txt`：

```text
湾口手记

第一章 潮线

清晨，巡岸人记下了第一道潮线。

风把旧木牌吹得轻轻作响。
```

在项目目录运行以下命令。章号从 0 开始；锚点须是清洗、纠错后仍原样保留且在该章中唯一的一段。替代文本描述图像，图注则是读者看到的文字。

```powershell
python tools/make_chapter_texture.py tidal-contour chapter.png --chapter 0 --anchor "清晨，巡岸人记下了第一道潮线。" --alt "细密弯曲的浅砂色潮线" --caption "图一：湾口潮线纹样。"
autobookforge convert book.txt --format epub --inline-figure chapter.json --correct-level 0 --no-cover --font-embed none -o ./texture-output
```

首条命令同时创建相邻的 `chapter.png` 和 `chapter.json`，不会覆盖已有文件。不加上述四个选项时只生成 PNG。可将 `tidal-contour` 改为 `ledger-weave` 生成交错格纹。如果清单写入意外失败，新 PNG 可能留下；重试时换一个未使用的文件名。导出时会校验图像字节和原稿位置。这是章内插图，不是整页底图或印刷样张。


## 把插图放在章题之后、正文之前

可改用 `--chapter-title` 选择开场图，不要同时使用 `--anchor`。保存 [开场图示例书稿](CHAPTER-OPENER-FIGURE.md)为 `opening.txt`，再运行：

```powershell
python tools/make_chapter_texture.py tidal-contour opener.png --chapter 0 --chapter-title "第一章 潮线" --alt "细密弯曲的浅砂色潮线" --caption "图一：湾口潮线纹样。"
autobookforge convert opening.txt --format epub --inline-figure opener.json --correct-level 0 --no-cover --font-embed none -o ./opening-output
```

生成的 `opener.json` 已填入图像摘要，无需再手动复制。章号和渲染出来的章题必须同时吻合；如果改了章题，请用新文件名重新生成。


## 两种结构不同的开场图

- `moon-gate`：900 × 360。偏心的未合圆门、细平台线和大块右侧留白，适合古典叙事或诗章。
- `field-specimen`：900 × 480。左侧折面标本图形，右侧细线节奏，适合田野笔记和观察章节。图形为装饰，不是实物鉴定图或测量数据。

两张用相同的中性纸色和线色，可用[开场图示例](CHAPTER-OPENER-FIGURE.md)里的两章分别生成，再用[清单合并命令](COMBINE-FIGURE-MANIFESTS.md)一起导出。章题仍为真实文字，图注和替代文本由作者写；不要把重要正文做进图里。它们是插图选项，不是新出版版式，也不是出版或版权审批。


### 开场图页面的留白

横排开场图章节会把章题、插图、图注和正文收进同一栏：窄屏两侧各留至少 16 像素，宽屏至少 28 像素，长行居中收窄。章题原有的装饰不再和开场图争抢视线。段后插图、无图章节和竖排章节不套用这组间距。关掉样式仍按章题、开场图、正文阅读。
