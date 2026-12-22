# 封面标题离裁切线多远？

用[登记插图封面候选](PREPARE-REGISTERED-COVER-PAIR.md)生成两张候选后，可以检查其中一张实际 PNG 的标题墨迹与裁切线间距。根据印厂要求自行填写安全边距；下例的 5 mm 仅为演示。

```powershell
$env:PYTHONPATH = "src"
python tools/check_registered_cover_title.py D:/book/pair/brief.json --brief-sha256 <原始摘要> --candidate-id full-width-panel --title "山雾手记" --margin-mm 5
```

- 支持 `contained-plate` 和 `full-width-panel`。检查精确简报、书名字段以及实际 PNG 摘要；从固定纯色标题区读取可见墨迹范围，再按简报指定的成品毫米尺寸计算到左、上、右、下边的距离。
- `MEASURED` 只表示测量条件成立，不是排版、印刷或出版批准。不能识别图上文字或证明字形正确，也不衡量纸张、油墨、观看距离、实际小尺寸识读。对比值只是纯色端点的 sRGB 比值，并非图中文字各像素的对比度。
- `HOLD`（退出码 1）表示有技术问题、颜色与已知标题区不合、墨迹顶到测量边缘或未达指定安全边距。修改后重建候选和简报，再由人审查。外来封面、插图叠字、书脊、二维码等不适用。

如还需核对作者署名，附加 `--byline-margin-mm 5`。它独立测量署名墨迹、纯色对比值和四边间距：即使书名通过，署名仍可能因过于靠边而进入 HOLD。署名文本来自同一份已绑定简报；不是图片文字识别。省略这项参数时保持原有只测标题行为。
