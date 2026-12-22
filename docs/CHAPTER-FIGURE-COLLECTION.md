# 给一本 EPUB 的多章分别配图

单张图仍按[原有清单](CHAPTER-OPENER-FIGURE.md)填写。若要一次为多章配图，用如下集合清单。将两个现有单图清单的完整对象依次放进 `figures`，并把清单和各自不同的 PNG 放在同一本地目录。同一章只选一张，按最终导出的章节从 0 编号。

```json
{
  "schema": "autobookforge.chapter-figures.v1",
  "figures": [
    {
      "chapter_index": 0,
      "placement": "chapter_opener",
      "chapter_title": "第一章 潮线",
      "png": "tidal.png",
      "sha256": "替换为 tidal.png 的小写摘要",
      "alt": "细密弯曲的浅砂色潮线",
      "caption": "图一：潮线纹样。"
    },
    {
      "chapter_index": 1,
      "placement": "chapter_opener",
      "chapter_title": "第二章 归岸",
      "png": "ledger.png",
      "sha256": "替换为 ledger.png 的小写摘要",
      "alt": "灰绿色交错格纹",
      "caption": "图二：归岸格纹。"
    }
  ]
}
```

可以用[纹理命令](PREPARE-CHAPTER-TEXTURE.md)先生成这两张原创几何图及单图清单，也可放入来自[本地素材登记表](LOCAL-ASSET-REGISTRY.md)的单图清单对象。样稿可用[开场图示例](CHAPTER-OPENER-FIGURE.md)里的两章。把集合另存为 `figures.json`：

```powershell
autobookforge convert opening.txt --format epub --inline-figure figures.json --correct-level 0 --no-cover --font-embed none -o ./figure-output
```

支持 2–8 张，仅支持不带分段纹样的横排 EPUB。单图 PNG 不超过 8 MiB、长边不超过 8192 像素、面积不超过 1600 万像素；整组不超过 16 MiB 或 2400 万像素，集合清单不超过 16 KiB。支持章首和段后两种原有位置，不能混写一个对象的两种定位字段。集合中的顺序不改变章序或包内图片编号；任何一处位置或文件核对失败，都不会写出这次的 EPUB。使用图像前仍须人工核对来源和许可。只有全部选章首位置时，才能搭配一条[章末注释](AUTHORED-SCHOLARLY-NOTE.md)；不与其他结构版式组合。
