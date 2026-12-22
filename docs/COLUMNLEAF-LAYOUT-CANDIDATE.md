# 竖笺：原生竖排的短章与诗节

这个候选专为已选择竖排的古典文字、短章和诗集设计。章题成为正文右侧较醒目的竖向起读栏；正文按竖排阅读轴限制每栏长度，短屏幕也不使用固定页高。作者明确选定的诗行保留硬换行，诗节之间以栏距和细线区别，遇到长诗行时用样式为续行留出缩进。作者的章末注释仍是章末注释，注号和返回链接保留。

它依赖阅读器实际支持竖排。单独选择样式而不启用竖排，不会将正文旋转。没有添加自动纵中横，也不替换原有数字、字母或标点；阅读器如何呈现混排文字要实机核对。

将例文保存为 UTF-8 的 gathas.txt：

```text
第一章 寒灯

她取出旧册，对照封皮上的题记。

寒灯照旧窗。

小雨落长廊。

纸签写的是编号 ABF 27。

账册标记 1923 年。

后来把这些诗句和原书一起归档。

第二章 附记

这章没有选中的诗句或注释，仍按书稿中的段落顺序阅读。
```

把诗节选择保存为 verse.json：

```json
{
  "chapter_index": 0,
  "stanzas": [
    ["寒灯照旧窗。", "小雨落长廊。"],
    ["纸签写的是编号 ABF 27。", "账册标记 1923 年。"]
  ]
}
```

把原有章末注释保存为 note.json：

```json
{
  "chapter_index": 0,
  "paragraph": "她取出旧册，对照封皮上的题记。",
  "label": "笺一",
  "note": "册内的 27 号为旧藏编号，不是版次或页码。"
}
```

```powershell
autobookforge convert gathas.txt --format epub --style columnleaf --vertical --ornament none --authored-verse verse.json --scholarly-note note.json --correct-level 0 --font-embed none --no-cover -o ./columnleaf-output
```

中文别名是 `竖笺`。输入选择遵守[诗节](AUTHORED-VERSE.md)、[章末注释](AUTHORED-SCHOLARLY-NOTE.md)及[竖排 EPUB](VERTICAL-EPUB.md)的限制。实产横竖排已核对诗行、文字、数字、目录、注释链接以及竖排翻页方向；暂无窄屏几何、字体替代、目标设备、纸版分栏或出版签收证据。
