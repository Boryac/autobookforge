# 叙语 Taleschat｜对白叙事版式候选

让普通小说正文维持安静的窄阅读面，而作者明确指定的双人对白构成一个独立会话区。原生说话人标签与正文在同一个气泡中但有明确层级，宽屏采用相对更窄的左右气泡，小屏允许更宽的长消息折行。左右角色只认作者输入，不推断身份、替换台词或生成头像；浅深色支持依赖阅读器色彩定义，打印降级保留原文。

```powershell
autobookforge convert book.txt --style taleschat --authored-chat chat.json --inline-figure opening.json --format epub --no-llm --correct-level 0 -o ./chat-proof
```

中文别名 `叙语`。现有 [对白气泡](AUTHORED-CHAT-BUBBLES.md) 和 [章首插图](CHAPTER-OPENER-FIGURE.md) 仍要求原文唯一精确匹配。亦可提供已经人工审核的[整书组合清单](AUTHORED-COMPOSITION.md)。

实际 EPUB 已验证全部原文说话人/台词、左右侧标记、插图字节与基础样式一致。资源保护期间不新增浏览器渲染，深浅色、200% 字体、长对白、实际阅读器及印刷均待验证。本候选不是正式合格样式。