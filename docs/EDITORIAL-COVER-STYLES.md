# 两种不依赖 LLM 的中文封面结构

这两种是主动选择的封面样式。默认封面和原有样式不变；新样式只画你提供的书名、作者和可选副题，不补出版社、ISBN、推荐语或工具标识。

- **`folio` · 左排留白**：较大的宋楷类标题从左侧起排，用细线限定标题区域，保留大片空纸。适合散文、诗集、文献札记，以书名为视觉重心。
- **`plate` · 画版式**：较紧凑的居中章幅，上方放书名和副题，下方放原创墨色台地几何图版，作者独立落在图版下。适合观察手记和带画意的叙事。图版是装饰，不冒充实地图片或馆藏。

两种使用同一套暖白纸色与墨色，区别主要来自视觉结构，而不是换颜色。封面文字由系统已有字体渲染，不下载字体；本机没字形或标题过长放不下时会拒绝，避免用方框或裁切代替。建议短书名用原始文字，长标题优先由作者决定断行；自动断行不理解词义。

```powershell
autobookforge convert opening.txt --format epub --cover --no-llm --cover-style folio --title "湾口手记" --author "李青" -o ./folio-output
autobookforge convert opening.txt --format epub --cover --no-llm --cover-style plate --title "湾口手记" --author "李青" -o ./plate-output
```

这里使用[示例书稿](CHAPTER-OPENER-FIGURE.md)；对真实项目请以作者提供的题签为准，并检查书封缩略图和实际尺寸。要做[宣发 PNG](PREPARE-COVER-PROMOS.md)或[封面展开样张](PREPARE-COVER-WRAP.md)，先确定最后采用的封面，再固定其文件摘要。封面样稿不代表印刷、字体授权或出版审核通过。


关闭 LLM 后，标准 EPUB 导出会把生成的 PNG 原样收进包内，并标记为封面。若启用了 LLM 封面设计，它可能优先使用另行设计的封面；若本地字体或标题导致封面生成失败，当前导出也可能照常生成无封面的 EPUB。交付时请先核对包中确实包含所选封面。
