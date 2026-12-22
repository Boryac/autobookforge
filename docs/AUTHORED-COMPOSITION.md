# 一本书，多种原文版式

在一本小说里，书信、聊天记录和时间线可以各自采用适合的版式，不必把整本书套进同一个样式。没有选中的章节照常排版。正文和版式都来自作者指定的原稿内容，不调用模型，也不替作者写句子。

1. 按指引为要排版的章节准备相邻的清单文件：[书信](AUTHORED-LETTER.md)、[对话气泡](AUTHORED-CHAT-BUBBLES.md)、[时间线](AUTHORED-TIMELINE.md)。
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

- 2–4 个章节，至少两种不同版式，每个章节最多一个选段。清单顺序不会改变书稿顺序。
- 子清单用不同的同目录文件名，仅用英文字母、数字、下划线或连字符，不能指定子目录、绝对路径或链接。
- 每个选段必须在原稿里只有一处连续匹配，并在最终章中再次精确匹配。章名、章号、原文或位置不符时会停止，不用普通段落替代，也不覆盖旧输出。明确章号冲突会[在切章前拦截](AUTHORED-CHAPTER-SCOPE.md)。
- 当前支持离线横排 EPUB。组合清单不能与其他显式结构参数或分段纹样同用；不自动加入图片、底纹或素材。静态结构与正文顺序已验证，不代表实机阅读器、纸书或视觉出版级验收。
