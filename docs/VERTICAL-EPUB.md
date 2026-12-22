# 竖排 EPUB 的栏向与翻页

用 `--vertical` 导出竖排 EPUB 时，正文样式仍使用从右向左排列的竖栏（`vertical-rl`）。EPUB 的书脊清单也声明了右向左的翻页方向；这不在正文或目录写入文字方向属性，也不把数字改写成汉字或合排。

例如，已有作者选段时可以这样验证：

```powershell
autobookforge convert old-records.txt --format epub --style guoxue --vertical --authored-verse verse.json --scholarly-note note.json --correct-level 0 --font-embed none --no-cover -o ./vertical-output
```

诗节与章末注释的选段分别按[诗节指南](AUTHORED-VERSE.md)和[注释指南](AUTHORED-SCHOLARLY-NOTE.md)填写。实产横排与竖排对照确认：硬换行、正文的字母和数字、注号与返回链接、章内容和目录的顺序不变；只有已选择竖排的 EPUB 请求右向左翻页。

这项修正不是新增排版候选，也未验证目标阅读器是否采纳翻页提示、如何处理数字方向、如何分页，或纸样效果。现有竖排限制和对不支持组合的限制不变。
