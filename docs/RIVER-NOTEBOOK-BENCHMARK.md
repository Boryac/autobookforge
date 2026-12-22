# 五章离线样书：《河雾手记》

这是一篇虚构短篇。封面和第一章共用同一幅原创程序山水；第二章换成枝叶版画，为故事中的叶脉线索服务。前四章分别用书信、聊天气泡、时间线和可往返旁注表达原稿，末章留白回到普通正文。样书使用横排开卷候选（`openfolio`），没有调用模型，也不引入外部素材。

从项目根目录运行现有的样书回归测试：

```powershell
$env:PYTHONPATH = "src;tools"
python -B -m unittest test_river_notebook_benchmark
```

测试会在临时目录生成完整 EPUB，并核对目录、书脊顺序、真实封面字节、两张开章图的摆放和原署名、四种结构的原文与旁注往返链接，以及未标注章节保持普通正文。测试使用注明为模拟的人工选图记录；不会动用真实审批，也不保留临时测试包。

要自建同类样书，依次准备[原创素材包](PREPARE-PROCEDURAL-ASSET-PACK.md)、[多章插图](PREPARE-REGISTERED-FIGURES.md)、[原稿结构组合](AUTHORED-COMPOSITION.md)和[经人工审阅的封面候选](REGISTERED-COVER-TO-EPUB.md)。在同一个出版任务中使用原始受审 PNG，不要在导出时再生图。复杂组合通过现有 Python 出版接口导出；简单的经审封面命令不接受全部组合参数。

这是一份结构和素材一致性基线，不代表全部版式、真实设备渲染或实体印刷已经验收。
