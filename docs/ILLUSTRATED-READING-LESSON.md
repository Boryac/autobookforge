# 给亲子共读加一张图和两个阅读区

这是一种可重排的横排 EPUB 结构，不是固定画页。宽屏图文并排，窄屏顺序是图与图注、一起读、给家长。关闭样式后仍按这个顺序阅读。

先准备原稿 `reading.txt`（UTF-8）：

```text
沿岸观察笔记

第一章 雨停以后

下午的雨刚停，石阶和院墙还挂着水珠。我们沿着院门旁的小径慢慢走，边走边把见到的东西写在一张纸上。院里很安静，只有檐下偶尔传来滴水的声音。

积水里有一片叶子。你看，它在风里转了一个圈。

请让孩子先说自己看见了什么，再一起用一句话记下叶子的方向。

我们继续往前走，把刚才写下的那句话读了两遍。
```

先用 `python tools/make_chapter_texture.py tidal-contour lesson.png` 生成一张示例纹理。将下面的清单存为同目录的 `lesson.json`；使用命令输出的 SHA-256 替换 `PNG_SHA256`。纹理仅用于跑通示例；实际书稿请换成相关、已获许可的图片，并改写替代文字和图注。

```json
{
  "chapter_index": 0,
  "child": "积水里有一片叶子。你看，它在风里转了一个圈。",
  "parent": "请让孩子先说自己看见了什么，再一起用一句话记下叶子的方向。",
  "png": "lesson.png",
  "sha256": "PNG_SHA256",
  "alt": "沙色背景上的细弯线",
  "caption": "此处的弯线纹理仅用于版式示范。"
}
```

```powershell
autobookforge convert reading.txt --format epub --illustrated-lesson lesson.json --correct-level 0 --no-cover --font-embed none -o ./reading-output
```

- 章号从 0 开始。清洗后，两行都必须在所选章唯一出现，且儿童段直接在家长段之前。中间可以有空行；不会自动编写家长提示。
- 清单不超过 16 KiB，只接受相邻的单张静态 PNG。图像摘要不等于获得使用许可；程序只核对文件与清单。
- 仅支持横排 EPUB，不与其他结构选段、插图或分段纹样同时使用。图像或文本定位不符时，不替换已有 EPUB；未验收固定版式、图像坐标绑定或印刷。
