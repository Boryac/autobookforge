# layout-proof-cjk 版式对照样本说明

`examples/layout-proof-cjk.md` 是一份原创合成的现代中文短篇节选，仅作为受控比较输入，不是出版级输出证据。人物、地点、情节与短诗均为虚构；本说明已明确标注该文件为原创合成测试样本，样本文件本身则直接从 H1 开始，以满足严格解析器的要求。

## 测试范围

- 仅使用仓库现有 `abf.exe convert` 流程，不新增转换逻辑或样式实现。
- 核心调用固定为 `abf.exe convert --heading-policy markdown-atx-hierarchy --section-navigation --formats epub`，输入为 `examples/layout-proof-cjk.md`。
- 分别测试现有四种样式：`simple`、`literary`、`business`、`classic`。
- 四种样式均仅作为候选（candidates），尚未接受；不得在记录或结论中表述为正式主题、默认样式或已通过验收。
- 全程离线执行，不调用 LLM，不联网抓取，不加载在线字体，也不使用 AI 改写或总结。
- 每个样式使用固定且互不覆盖的输出目录，不得复用同一目录、时间戳目录或临时目录。

已验证的现有遗留缓存缺陷：同一稿件与同一输出目录先运行 `simple` 再运行 `literary` 时，缓存命中会跳过重建，EPUB 行高仍保持 1.8；而将同一 fixture 通过现有本地 CLI 输出到独立目录重新生成 `literary` 时，行高为 1.9（2026-12-21）。此处仅记录该缺陷，不表示已修复，也不表示显式指定 `--heading-policy markdown-atx-hierarchy` 时存在相同的预设缓存问题。

仓库根目录下的可复制示例（以 `simple` 为例）：

```text
abf.exe convert examples/layout-proof-cjk.md --preset simple --heading-policy markdown-atx-hierarchy --section-navigation --formats epub --out out/layout-proof-cjk/simple
```

## 固定输出目录

| 样式 | 固定输出目录 |
| --- | --- |
| simple | `out/layout-proof-cjk/simple/` |
| literary | `out/layout-proof-cjk/literary/` |
| business | `out/layout-proof-cjk/business/` |
| classic | `out/layout-proof-cjk/classic/` |

在仓库根目录将 `examples/layout-proof-cjk.md` 作为输入，按当前 `abf.exe convert` 的实际参数名指定上表中的样式和对应输出目录；转换核心参数必须保持为上述命令。每个样式只写入自己的目录，并保留生成的 EPUB 与检查记录。

## 证据清单

四个样式分别检查并留存证据：

- **字体层级（typography hierarchy）**：两个 H1 章节标题是否同级一致；H2/H3 在字号、字重、间距上是否层级清晰、不跳级；章节标题、小节标题与正文的区分是否稳定。
- **行文节奏（line rhythm）**：正文行距、段距与对齐是否一致；两段短对话是否自然成段；四行短诗是否每行独立且与正文有明确区分；175 字长段在换行、避头尾、标点挤压和孤行控制上的表现。
- **页边距（margins）**：页面边距、内边距与安全区域；在 320 px 和 778 px 宽度下文字不贴边、不裁切、不横向溢出；各级标题、普通段落与长段的边距是否协调。
- **链接与字体（links/fonts）**：`--section-navigation` 生成的目录与章节链接是否覆盖两个章节及 H2/H3 锚点、跳转是否正确；是否存在死链或外部资源依赖；离线状态下中文字体以及引号、分号、冒号、顿号与破折号“——”是否正常显示，无缺字、无 tofu、无错误回退。
- **视口与字号对照**：在 **320 px** 和 **778 px** 两档宽度下，分别以**正常字号**和**放大字号**检查；每组合保存可复核的截图或检查记录，并注明样式、宽度和字号。

## 实际离线证据范围

- 四种内置预设均生成了相同的 H1/H2/H3 两章结构。
- 基础正文行高：simple=1.8、literary=1.9、business=1.7、classic=2.0。
- 结构相同意味着四个可比较的候选，不代表四套独立设计已获接受。
- 本次仅以 ZIP/XHTML/CSS 形式检查产物，未运行 EPUBCheck，也未在真实浏览器、电子阅读器或打印输出中验证。

## Field 原生导出：单独验收入口（待接入）

Field 不计入上面的四预设对照。按 [Field 版式草案](field-observation-cjk.layout.md) 验收时，先用同一份原稿生成普通版与 Field 版：两版各有 2 个正文章节、4 个 H2、5 个 H3；目录及其片段目标逐一对应且唯一，原可见文字和阅读顺序不变。Field 每条获作者明确指定的测点记录只包含自己的 H3 和原段落，共享注释仅出现一次、位于两条记录之后且在两个记录容器之外。未标注的同形段落保持普通正文；作者定位缺失、过期或不唯一时不得部分应用。

各项证据分别绑定同一 EPUB 产物摘要：结构与目录、EPUBCheck（版本和结果）、浏览器与关闭 CSS 的线性序、电子阅读器实测、独立印样和编辑审阅；如使用外部素材，再记录实际嵌入字节与来源、许可及声明。浏览器证据不替代读器或印样，任何缺项均标为未验，不据此认定出版级。

## 尚未验证与结论边界

- 本样本只是受控比较输入，不能单独证明输出达到出版级质量。
- 物理电子阅读器与打印输出尚未验证；完成真实设备及打印检查前，不得声称已通过相关验收。
- 四个样式仍为候选，尚未接受；比较记录应逐项列出证据与差异，不预设有胜出样式。
