# 表册 Registryfolio｜资料查阅版式候选

为有原生参考表格的数据资料、研究札记和清单式非虚构设置两种阅读面。普通段落约束在较窄中心栏，确切资料表使用全部可用宽度；表题、原生列标题、行标题和单元格保持原始顺序，小屏单元格允许自然折行，不把表格切成图或伪造指标。宽屏采用较窄标签列和较宽说明列；打印重复表头只是标准样式提示，实际跨页尚需验收。

```powershell
autobookforge convert book.txt --style registryfolio --reference-table table.json --format epub --no-llm --correct-level 0 -o ./registry-proof
```

中文别名 `表册`。须按[参考表格](AUTHORED-REFERENCE-TABLE.md)提供原稿中明确的表题、双列标题和行数据；可以与其他章节组合清单同书使用（不能重复传单独参数）。

实际 Python EPUB 验证了章 XHTML 与基础样式一致、表题和行列标题原生存在、长标识符内容未变。当前资源保护下暂未做浏览器宽窄屏、大字、实际设备、跨页印刷和正式编辑通过，不计为认证的出版模板。