# 本地出版工作流｜从原稿到审阅件

面向第一次使用的作者，从上到下做即可。默认离线、不需要 LLM；每次输出使用不同目录，原稿和过往有效样书不覆盖。本文覆盖已经有实现和具体验证的本地功能，不是全 PRD 的完成声明。

## 第一步：整理并保留原稿

- 想先看文本效果？用 TXT 走 README 的快速转换。第一次建议选择 `--correct-level 0 --no-llm`，确认章节、内容、段落与标点是否保持预期，再选纠错强度。
- 想从应用里调整结构？Studio 可插章、拆章、合章，先预览再确认，支持相应撤销；Ctrl/⌘+K 打开命令面板。保存本地便携草稿。
- [便携草稿和原生 Bookfile 往返](STUDIO-DRAFT-TO-BOOKFILE.md)只接受能准确表示的原稿结构，不能表示的内容拒绝转换。当前桌面完整打包和物理阅读体验仍需要验收。

## 第二步：按内容选择设计

不是每本书都应该用同一种版式。选择与内容相符的排版，而非无目的地添加图案。

| 你的原稿 | 可选的真实结构 |
| --- | --- |
| 古籍、历史 | [纪事条目](AUTHORED-ANNALS.md)、[章首题辞](AUTHORED-EPIGRAPH.md)、[章末注释](AUTHORED-SCHOLARLY-NOTE.md)、[侧注](AUTHORED-SIDENOTE.md) |
| 小说、对话和诗歌 | [剧本选段](AUTHORED-DRAMATIC-SCRIPT.md)、[诗行](AUTHORED-VERSE.md)、[对白气泡](AUTHORED-CHAT-BUBBLES.md) |
| 知识与学术 | [参考表格](AUTHORED-REFERENCE-TABLE.md)、[术语表](AUTHORED-GLOSSARY.md)、[技术步骤](AUTHORED-TECHNICAL-PROCEDURE.md) |
| 教材、图书 | [角色分册](EXERCISE-EDITIONS.md)、[自测题](AUTHORED-SELF-CHECK.md)、[亲子读区](ILLUSTRATED-READING-LESSON.md)、[固定版](FIXED-LAYOUT-EDITION.md) |
| 杂志、图文 | [杂志式图文](AUTHORED-MAGAZINE-FEATURE.md)、[多章图版](CHAPTER-FIGURE-COLLECTION.md)、[章节底纹](AUTHORED-CHAPTER-WATERMARK.md) |

这些是作者显式指定的内容结构及独立的候选版式。部分清单不能互相组合；请按各自指南，不假定选项任意兼容。每套预设不得等同于一套出版合格样书。当前验收证据及缺口参见[出版就绪复核](PORTFOLIO-READINESS.md)。

## 第三步：素材和封面

先确定用途、来源、归属及授权，再[登记](LOCAL-ASSET-REGISTRY.md)和[按用途查询](BROWSE-LOCAL-ASSET-REGISTRY.md)，选择明确授权范围内的素材。[批量选用](PREPARE-REGISTERED-FIGURES.md)只在全部声明通过本地摘要核对后生成清单。公开素材候选见[来源指南](OPEN-ASSET-SOURCES.md)，链接不等于素材已经下载、获权或嵌入。

可使用[离线中文封面构图](EDITORIAL-COVER-STYLES.md)、[系列封面章节](EDITORIAL-COVER-STYLES.md)。外部模型生成的封面也应当[明确核对并审阅候选](REVIEW-COVER-CANDIDATES.md)；技术指标通过或人工接受不等于出版批准。印前再检查[分辨率](ASSET-PRINT-QUALITY.md)和[封面展开样张](PREPARE-COVER-WRAP.md)。

## 第四步：纠错、审阅与交付

1. 先阅读[成对标点修订](REVIEW-PAIRED-PUNCTUATION.md)、[术语作者批准](APPROVE-AUTHORED-GLOSSARY.md)；有疑问的提示应由作者确认，绝不自动改写原稿。
2. 从离线导出目录选中实际 EPUB。Web 交付总预检可检查当前文件摘要、本地交付、静态无障碍和可选 ISBN（[指南](WEB-EPUB-DELIVERY-PREFLIGHT.md)）；实际 Web 服务需要完整运行环境。
3. 仅针对确切样书的明确问题，可用[主语言修补](REPAIR-EPUB-PRIMARY-LANGUAGE.md)生成新文件；修补后重新核验。
4. 纸书导流和电子书链接使用[同一作者声明及矢量二维码](AUTHORED-EXTERNAL-LINK.md)，实际书与实际 SVG 可互相复核；实体扫码和目标网址仍需人工检查。
5. 定稿后[归档实际 EPUB](ARCHIVE-EPUB-DELIVERY.md)。恢复是新文件副本，不会修改原稿或当前项目。
6. 试读、作者主页、书系主页及版本修订属于本地 Reader 工具，[书系主页](../tools/web-reader/SERIES-HOME.md)、[确切版本问题卡](../tools/web-reader/ISSUE-CARD-V2.md)、[修订回执](../tools/web-reader/REVISION-RECEIPT.md)有各自公开范围限制。

## 第五步：独立出版验收

| 验收 | 要求 |
| --- | --- |
| 结构与内容 | 检查原稿阅读顺序、目录、替代文本、声明素材、引用和确切产物 |
| 浏览器和 EPUB 阅读器 | 同一字节的样书、字号放大、窄屏/宽屏、关闭 CSS 与实际目标设备 |
| 印刷 | 实际物理样纸、对页、装订、出血线、字面、图片分辨率及色彩 |
| 权利和编辑 | 作者及素材使用权、校对结论、人工审美确认 |

出错应先查明原因，再对新副本重做。任何本地摘要、浏览器模拟、AI 打分或技术预检均不能替代真实验收。开发者可从[PRD 核对](PRD-V2-STATUS-AUDIT.md)看当前证据与后续缺口。
