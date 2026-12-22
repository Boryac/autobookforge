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


## 透明章题底纹：织物与墨晕

`linen-swatch` 是留白逐渐收束的稀疏交织短线，适合札记、书信和纪实章节；`ink-edge` 是右侧多层羽化墨形，适合古典叙事、诗集或人文随笔。两款都是 720 × 360 的原创程序 PNG，不含外购素材或扫描原图，几何不同，不靠换色区分。

```powershell
python tools/make_chapter_texture.py linen-swatch linen.png
python tools/make_chapter_texture.py ink-edge ink.png
```

每条命令输出 PNG 的 SHA-256、来源标识和建议署名 `AutoBookForge 程序纹样`。将两份 PNG、各自摘要与署名填入[多章底纹清单](AUTHORED-CHAPTER-WATERMARK.md)，指定两章不同的准确章名与章号，然后用 `--chapter-watermark` 导出。无需把底纹当作插图，也不能给这两个预设传 `--anchor` 或 `--chapter-title`。

透明背景可顺应阅读器主题；底纹只在章首背景显示，不进入正文。关闭 CSS 时底纹消失，章名和署名仍可读。深色、灰阶和实际印刷表现仍应单独校样，不应放大当作满版出血图。


## 多枝植物版画开章图

`botanical-engraving`（900 × 420）在暖纸底上，用弯曲分枝、深浅叶脉、局部交叉刻线和小花芽构成一幅较细致的原创程序插图。不同于 `field-specimen` 的单叶图表构图，适合自然札记、散文或植物主题手记。它不是物种鉴定图，也不是扫描、外购或模型生成的作品。

用[开章图示例](CHAPTER-OPENER-FIGURE.md)中的 `opening.txt` 试导：

```powershell
python tools/make_chapter_texture.py botanical-engraving engraving.png --chapter 0 --chapter-title "第一章 潮线" --alt "带有细纹的抽象枝叶版画" --caption "章首纹样。AutoBookForge 程序植物版画"
autobookforge convert opening.txt --format epub --inline-figure engraving.json --correct-level 0 --no-cover --font-embed none -o ./engraving-output
```

PNG 中没有正文或标题文字。图版在深色阅读主题中仍保留自身纸底；关闭 CSS 时正文、标题和替代文本不依赖图案。实际细线印刷效果需按成品尺寸校样。


## 河雾山水开章图

`river-mist-landscape`（900 × 420）以偏左的多层远山、斜向浅河和右下疏松构成章首横图，不同距离的墨色、淡纸纹与断续水线各自服务于层次。可用于古典叙事、地理志或游记开章。它是工具绘制的原创程序插图，不对应历史画作、真实地貌或馆藏，不含下载或模型生成的素材。

用[开章图示例](CHAPTER-OPENER-FIGURE.md)中的 `opening.txt` 试导：

```powershell
python tools/make_chapter_texture.py river-mist-landscape mist.png --chapter 0 --chapter-title "第一章 潮线" --alt "疏松立在近岸，浅河穿过远山" --caption "河岸烟岚。AutoBookForge 程序山水"
autobookforge convert opening.txt --format epub --inline-figure mist.json --correct-level 0 --no-cover --font-embed none -o ./mist-output
```

图版与正文分开，在深色主题保留自身浅纸底；小屏时仍可看出岸线和留白，细松针不是阅读所必需的内容。实体印刷需另行按成品大小校样。
