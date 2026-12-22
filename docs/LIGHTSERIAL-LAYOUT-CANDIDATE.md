# 轻文：连续叙事与独立系统面板

这一候选服务以小说正文为主、偶尔穿插系统提示的作品。章题和叙事安静地沿单栏阅读；当作者显式选中系统面板，宽屏中的面板框可以伸展到栏外，标题与内容仍控制在线宽内。它不是对话气泡：没有头像、评分条、假按钮、动画或自动生成的提示。窄屏和打印使用原顺序的单栏，面板不遮住正文。关闭样式，原生标题和内容仍出现在同一段阅读顺序里。

把例文保存为 UTF-8 的 evening.txt：

```text
第一章 亮灯

她开玩笑说：“【系统】可没有替我值夜班。”

【系统】夜线日志

东门值班表已经更新。

资料箱仍放在窗下。

她把手稿翻到背面，接着写下今天的见闻。

第二章 门外

这章只保留普通叙述，她在门边坐了一会儿，等雨停了才回到屋里。
```

把确切选中的原文写入 panel.json：

```json
{
  "chapter_index": 0,
  "chapter_title": "第一章 亮灯",
  "title": "【系统】夜线日志",
  "rows": ["东门值班表已经更新。", "资料箱仍放在窗下。"]
}
```

```powershell
autobookforge convert evening.txt --format epub --style lightserial --authored-system-panel panel.json --correct-level 0 --font-embed none --no-cover -o ./lightserial-output
```

可用中文别名 `轻文`。按[系统面板清单](AUTHORED-SYSTEM-PANEL.md)选择；不传清单就保留普通正文，即使原文写有“系统”字样也不会变成面板。也可由[整书组合](AUTHORED-COMPOSITION.md)在指定章节使用该结构，仍遵守现有组合限制。

已核对实产 EPUB 中的确切对白、原生标题标记、面板内容和目录；尚未验证实际窄屏和放大字号的视觉效果、实机阅读器、暗色主题或印刷。此款是 Python EPUB 候选，未获得出版级核准。
