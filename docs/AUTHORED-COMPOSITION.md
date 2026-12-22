# 一本书，多种原文版式

在一本小说里，书信、聊天记录和时间线可以各自采用适合的版式，不必把整本书套进同一个样式。没有选中的章节照常排版。正文和版式都来自作者指定的原稿内容，不调用模型，也不替作者写句子。

1. 按指引为要排版的章节准备相邻的清单文件：[书信](AUTHORED-LETTER.md)、[对话气泡](AUTHORED-CHAT-BUBBLES.md)、[时间线](AUTHORED-TIMELINE.md)、[旁注](AUTHORED-SIDENOTE.md)和[自测](AUTHORED-SELF-CHECK.md)。访谈清单见下文。
2. 把这些清单放在同一目录，创建 UTF-8 的 design.json。清单里的章名填写最终目录中显示的标题；每个子清单里的章号从 0 开始。
3. 用组合清单导出，不要同时重复传入各版式的参数。

```json
{
  "schema": "autobookforge.authored-composition.v1",
  "placements": [
    {"kind": "letter", "chapter_title": "第一章 来信", "selection": "letter.json"},
    {"kind": "chat", "chapter_title": "第二章 夜谈", "selection": "chat.json"},
    {"kind": "timeline", "chapter_title": "第三章 纪事", "selection": "timeline.json"}
  ]
}
```

```powershell
autobookforge convert book.txt --authored-composition design.json --format epub --correct-level 0 -o ./composed
```

## 要求与边界

- 2–12 个章节，至少两种不同版式，v1 每个章节最多一个选段。清单顺序不会改变书稿顺序。可选类型为 `letter`、`chat`、`timeline`、`sidenote`、`self-check`、`interview`、`verse`、`epigraph`、`procedure`、`reference-table` 和 `system-panel`。旁注保留正文和注释之间的双向链接；自测的答案已随 EPUB 打包，不能用于保密题库。
- 父清单最多 12 KiB，所有子清单合计最多 192 KiB，并且每份仍适用其版式自身的限制。子清单用不同的同目录文件名，仅用英文字母、数字、下划线或连字符，不能指定子目录、绝对路径或链接。
- 每个选段必须在原稿里只有一处连续匹配，并在最终章中再次精确匹配。章名、章号、原文或位置不符时会停止，不用普通段落替代，也不覆盖旧输出。明确章号冲突会[在切章前拦截](AUTHORED-CHAPTER-SCOPE.md)。
- 当前支持离线横排 EPUB。除章首插图和章题底纹外，组合清单不能与其他显式结构参数或分段纹样同用；不会自动加入图片、底纹或素材。静态结构与正文顺序已验证，不代表实机阅读器、纸书或视觉出版级验收。

## 同一本书加入章首插图

可以另外提供[一张或多张章首插图](CHAPTER-OPENER-FIGURE.md)。插图可以放在书信、对话或时间线所在的章节，也可以为普通章节配图。阅读顺序固定为章题、图片与图注、正文。段后图（包括章首图与段后图混合清单）、重复选章或失效的选图会停止导出，不会静默移除图片。

```powershell
autobookforge convert book.txt --authored-composition design.json --inline-figure openers.json --style marginal --format epub --correct-level 0 -o ./illustrated-book
```

侧题排版是可选样式。使用程序接口时，可同时传入经过独立审核且绑定原始 PNG 的封面，不必重新生成封面。

## 访谈：原文逐问逐答

用类型 `interview` 选择原稿中明确写出的 2–4 组问答。每个问题独立成行，每个回答包含 1–3 个原稿段落；允许空行，不识别普通对话，不补问答。下面的 interview.json 对应首章，父清单仍需另有至少一种版式。

```json
{
  "chapter_index": 0,
  "exchanges": [
    {"question": "最早的观察发生在哪里？", "answer": ["是在桥头。", "天刚亮。"]},
    {"question": "为什么要复查？", "answer": ["为了核对前后差异。"]}
  ]
}
```

宽版样式将问题与回答分列，窄版与无样式时按原顺序读完每问每答。长词有柔性换行样式；实际阅读器是否采用该样式尚未认证。

## 诗节与章前引语

- `verse` 沿用[诗节清单](AUTHORED-VERSE.md)：用 `stanzas` 数组逐节填写原文诗行，至少两行，最多八节、每节八行。按作者指定的节与行组织独立段落和硬换行，不自动识别、合并或续写诗句。
- `epigraph` 沿用[章前引语清单](AUTHORED-EPIGRAPH.md)：声明 `chapter_index`、`quote` 和 `attribution`。引语与署名必须是最终章节开头两个非空原文行，且后面还要有正文。署名保持原样，不补写出处，也不验证署名所述事实。

## 技术手册：操作、数据和练习分章

在操作章用 `procedure` 选用已写好的[技术工序清单](AUTHORED-TECHNICAL-PROCEDURE.md)，在数据章用 `reference-table` 选用[对照表清单](AUTHORED-REFERENCE-TABLE.md)，也可以另设自测章。工序保留原生顺序编号；对照表保留原生标题和行列标题。表格原稿每行使用与清单一致的 `左列 | 右列`，不得由工具补写步骤、警示或表格数据。`--style stepmanual` 可选工序候选样式；它只影响视觉排版。

## v2：同章组合两种不重叠结构

需要在同一章组合两种已验证的结构时，将父清单的 `schema` 改为 `autobookforge.authored-composition.v2`。两条记录使用不同的子清单文件，但必须指向相同的最终章号和章名。

- 同一章只允许以下四种组合：`epigraph` + `verse`（引语与诗节）、`chat` + `sidenote`（对话与旁注）、`procedure` + `reference-table`（工序与对照表）、`interview` + `sidenote`（访谈与旁注）。每章最多两个选段，不允许重复类型或其他同章配对。
- v2 共允许 2–12 条选段记录，子清单合计仍不超过 192 KiB。原稿与最终章节里，选段消耗的行均不可重叠；例如不能给同一行气泡台词或访谈答案另加旁注，也不能把同一行表名同时当作工序注意事项。
- 始终沿用原稿阅读顺序，记录排列不会交换结构的位置。原有章首插图可独立搭配。无需更改既有 v1 清单；v1 继续只接受跨章组合。

## 同一本书加入章题底纹

给不同的章节选[一到四张独立章题底纹](AUTHORED-CHAPTER-WATERMARK.md)，仍可在这些章节里排书信、诗节、对话等已选结构。底纹只出现在章题区域，不覆盖正文；章题和图源署名仍是能直接阅读的文字。

章首插图也可同时加入整书；默认不能与底纹选在同一章。所有图片继续使用作者指定的本地 PNG、章号、章题与摘要；失效、重复或冲突会拒绝整个导出，不静默删图。该组合适用于 v1 和 v2，不支持段后插图、竖排或分段纹样。图源与使用权需另行核实。

```powershell
autobookforge convert book.txt --authored-composition design.json --chapter-watermark watermarks.json --inline-figure openers.json --format epub --correct-level 0 -o ./illustrated-book
```

### 明确允许同章叠放两种图像角色

如果确实需要在同一章使用两张不同图片，在上述命令加上 `--stack-chapter-art`。两个清单里要分别选择同一个最终章号和章题，使用内容不同的 PNG；仅更换文件名不算不同图片。命令至少要有一处实际同章重合，否则会停止。其他章仍可只选一种图像。

```powershell
autobookforge convert book.txt --authored-composition design.json --chapter-watermark watermarks.json --inline-figure openers.json --stack-chapter-art --format epub --correct-level 0 -o ./stacked-book
```

此处不是把两张图压在同一层：底纹留在有实时文字的章题与署名区，插图与图注另起一块，然后才是正文。禁用样式时，装饰底纹不显示；章题、署名、插图、图注和正文仍按上述顺序出现。部分横版样式会回到纵向顺序，而不是强制双列。同章组合目前只通过静态 EPUB 结构核对，不属于既有底纹视觉审核结果。

## 在独立章节放系统面板

采用 `system-panel` 记录，将 [作者指定的系统面板子清单](AUTHORED-SYSTEM-PANEL.md) 放在父清单旁边。子清单的 `chapter_index` 和 `chapter_title` 必须与最终章节相符，`chapter_title` 同时与父清单的该条记录一致；然后填写原稿里实际存在的 `title` 和 `rows`。可以在其他章节排书信、气泡或其他结构，但无论 v1 还是 v2，系统面板本章不能再选第二种正文结构。既有作者指定插图与底纹规则不变。


## Web：选择准确的主清单及全部子清单

在 Web “上传整书结构清单”中，分别选择主清单（不超过 12 KiB）和其中引用的 2–12 个 JSON 子清单（合计不超过 192 KiB）。子清单以完全一致的简单文件名对应主清单，不能重复、漏选、额外上传或传入路径。整书选择仅支持单独离线横排 EPUB，不与其他 Web 结构清单、LLM 或分节页饰合用；TXT 也须非空且不超过 1 MiB。

先按“检查选段（不导出）”。原文、章节和结构全部匹配后，勾选确认同一稿件、清单与设置再转书。服务端用本次检查的精确字节和选项指纹拒绝过期或缺失的确认。任何文件或设置有改动都需要重新检查；完成转书仍要查看实际 EPUB。确认值由当前 Web 服务进程签发；重启或换进程后需要重新检查。该确认只用于核对资料一致性，不是对作者身份、出版、视觉效果或设备兼容性的证明。
