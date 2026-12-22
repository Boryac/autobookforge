# 把已有的单图清单合成多章插图清单

当两章或更多章已各自选好插图，不用手动复制 JSON。把 2–8 个[单图清单](CHAPTER-OPENER-FIGURE.md)和各自的 PNG 放在同一个普通本地目录，先准备好 AutoBookForge 的 Python 环境，再运行：

```powershell
python tools/combine_figure_manifests.py collection.json first.json second.json
autobookforge convert opening.txt --format epub --inline-figure collection.json --correct-level 0 --no-cover --font-embed none -o ./figure-output
```

`collection.json` 必须是新文件。工具只合并明确列出的清单，核对相邻 PNG 的字节摘要，拒绝重名图片、重复章号、重复内容和超限输入。输出按章序排列；命令里的清单顺序不影响包内图序。不会复制或覆盖图片，不寻找替代图，不核实出版许可。正式导出还会复查最终章题或段落、PNG 解码及像素上限。详见[集合清单规则](CHAPTER-FIGURE-COLLECTION.md)。
