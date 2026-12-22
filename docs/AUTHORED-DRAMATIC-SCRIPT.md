# EPUB 剧本选段：角色、对白和舞台提示

用 `--dramatic-script` 为章中一段已有的剧本文字指定角色 cue、对白和舞台提示。普通小说里的引号、冒号、括号不会触发转换，清单之外的文字保持普通正文。

## 试排一个虚构片段

把以下正文保存成 UTF-8 的 `script.txt`：

```text
关站以前

第一章 灯影两边

“找票吗？”简青隔着窗问。

简青：

窗下的蓝灯亮了。

（钟响，停顿。）

店员：

纸风车留在窗边。

卷后说明。
```

另存 UTF-8 清单 `script.json`：

```json
{
  "chapter_index": 0,
  "roles": [
    {"kind": "speech", "cue": "简青：", "speech": "窗下的蓝灯亮了。"},
    {"kind": "direction", "text": "（钟响，停顿。）"},
    {"kind": "speech", "cue": "店员：", "speech": "纸风车留在窗边。"}
  ]
}
```

```powershell
autobookforge convert script.txt --format epub --dramatic-script script.json --correct-level 0 --no-cover --font-embed none -o ./script-output
```

## 规则与限制

- `chapter_index` 是最终生成的章号，从 0 开始。整个选段在清洗和纠错后的该章内须唯一且连续出现（可以隔空行）；字符、标点和顺序须与清单一致。
- `speech` 对应相邻的两段：第一段为角色名或提示，第二段为对白。`direction` 对应一段舞台提示。一次支持 1–16 个角色条目，其中至少一条为 `speech`。UTF-8 JSON 上限 16 KiB，不接受额外或重复字段。
- 仅支持单独生成 EPUB，不能与章内插图、纪事条目、双语对照或分段纹样同时使用。清单无效或定位不唯一时先报错，不创建这次导出的 EPUB 或封面。
- 实际 EPUB 的对白与提示保留原顺序。合成样稿包内 XHTML 在 Windows Chrome 的 778 像素横排显示角色栏与对白栏，在 320 像素或关闭样式时按角色、对白、提示顺序展开；正常和 200% 文字测试未发现横向溢出。这不是实际 EPUB 阅读器、竖排剧本或印刷验收。

也可以与[另一个章节的时间线](AUTHORED-TIMELINE.md)同时导出为横排 EPUB。启用时间线会保留整稿的短行边界并停用自动猜测场景标题，包括剧本所在章；原稿请使用明确章节标记。
