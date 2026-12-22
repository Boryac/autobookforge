# 书札：在一册里读书信与记事

给书信选集、短篇日记和纪事文集用的一种可重排样式。普通叙述是较短的单栏。宽屏里的日期另有一条书信边栏，称呼与正文在主栏，落款单独收束；记事章的每条日期和事件上下相接，宽屏可以并排两条有原生编号的完整记录。不是分割连续正文的两栏，也不模拟纸张纹理或信封。

窄屏、打印或不支持网格时，保持先读日期、称呼、正文，再读落款；记事则按作者原有顺序逐条读。关闭样式时结构仍保留。日期、先后、署名和字词均以原稿为准，不推定日期或创造叙述。

将例文存为 UTF-8 的 memoir.txt：

```text
第一章 收信

雨停以后，他拆开书匣上的信。

六月初七

近邻你好：

旧书匣已经修好了，我把原来的木扣留在原位。

明日会有人送来一张新夹纸，请先放在书匣底下。

望安，小岑

他读完信才把旧书匣合上。

第二章 手札

他将信中的几件事按原记录抄在另一页。

木匣记事

初五

木匣从库房送回，底部沾了些泥土。

初六

清点后取出三张试纸，分别记下尺寸。

初七

收到邻人来信，旧木扣保持原样。

手札在此结束，余下的日期没有另作推断。
```

将书信清单存为 letter.json：

```json
{
  "chapter_index": 0,
  "date": "六月初七",
  "salutation": "近邻你好：",
  "paragraphs": [
    "旧书匣已经修好了，我把原来的木扣留在原位。",
    "明日会有人送来一张新夹纸，请先放在书匣底下。"
  ],
  "signoff": "望安，小岑"
}
```

将记事清单存为 timeline.json：

```json
{
  "chapter_index": 1,
  "title": "木匣记事",
  "events": [
    {"date_label": "初五", "event": "木匣从库房送回，底部沾了些泥土。"},
    {"date_label": "初六", "event": "清点后取出三张试纸，分别记下尺寸。"},
    {"date_label": "初七", "event": "收到邻人来信，旧木扣保持原样。"}
  ]
}
```

将整书清单存为 design.json：

```json
{
  "schema": "autobookforge.authored-composition.v1",
  "placements": [
    {"kind": "letter", "chapter_title": "第一章 收信", "selection": "letter.json"},
    {"kind": "timeline", "chapter_title": "第二章 手札", "selection": "timeline.json"}
  ]
}
```

```powershell
autobookforge convert memoir.txt --format epub --style letterdesk --authored-composition design.json --correct-level 0 --font-embed none --no-cover -o ./letterdesk-output
```

可用中文别名 `书札`。遵守[书信](AUTHORED-LETTER.md)、[时间线](AUTHORED-TIMELINE.md)和[整书组合](AUTHORED-COMPOSITION.md)的精确选段规则。两个章的实际 EPUB 正文、原生列表、署名和目录已核对，与对照版相同。尚未做浏览器几何、实机阅读、放大字号和印刷验收，不计作核准出版的模板。
