# 模拟计数：同一章的图、表与读图练习

这个试例用作者明确写下的四组**虚构数字**演示如何读图。没有测量、实验结论或外部来源。图版每一个有色格代表一个数；相同尺度和末尾数值同时呈现。实际数值还保留在 EPUB 的可读正文表格中，不依赖识图，也不把文字塞进图像来代替表格。

保存 UTF-8 `counts.json`：

```json
{
  "schema": "autobookforge.synthetic-count-plate.v1",
  "synthetic_only": true,
  "rows": [
    {"key": "A", "count": 3},
    {"key": "B", "count": 6},
    {"key": "C", "count": 4},
    {"key": "D", "count": 8}
  ]
}
```

从仓库根目录运行，把路径换成明确的本地文件：

```powershell
$env:PYTHONPATH = "src"
$sha = (Get-FileHash D:/book/counts.json -Algorithm SHA256).Hash.ToLower()
python tools/prepare_synthetic_count_plate.py D:/book/counts.json $sha D:/book/count-plate.png
```

接受 2–6 个不同的单字母大写 ID，以及 0–12 间的整数。这不是通用科学绘图工具。输出只生成一张新图，不覆盖旧图；终端回报源摘要、图片摘要和原始行，供作者核对。

把图作为[章首插图](CHAPTER-OPENER-FIGURE.md)，在[组合清单 v2](AUTHORED-COMPOSITION.md)的同一章节放置已写入原稿的 [reference-table](AUTHORED-REFERENCE-TABLE.md) 与读图 [procedure](AUTHORED-TECHNICAL-PROCEDURE.md)。表格的顺序与数字应逐项对照图版回报；图注说明它是模拟示例，替代文本概括并指向表格。改图或改表均需再次核对另一份内容，工具不会自动重写原稿。

`tools/test_synthetic_count_plate.py` 的实际输出验证图版填色格数与正文表格一致，原生阅读顺序为图 → 表 → 练习，另一个未选章节不变。这是针对这一份人工样本的验证，不是科学数据认证、设备或出版验收。
