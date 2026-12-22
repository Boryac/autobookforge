# 把指定对白排成左右对话气泡

普通小说对白不会自动加气泡。只改清单选定的一段，保留原有说话人、消息和阅读顺序。左右位置由编者为每句话选择，不用于推断说话人。

将示例保存为 UTF-8 的 `lantern.txt`：

```text
河岸夜行

第一章 灯亮以前

“要走了吗？”桥边的人摸了摸已经收好的雨伞。夜风很轻，远处有人正在把店门上的木牌翻到另一面。车站的铃声刚停，老桥只剩来往的脚步声。

林

我在东边的石阶。

许

我在灯下等你，雨停了再一块儿回去。

林

收到，我慢慢走过去。

“桥口很滑。”旁边的人又补了一句。这里仍是普通小说正文。
```

将清单保存为 UTF-8 的 `chat.json`：

```json
{
  "chapter_index": 0,
  "turns": [
    {"speaker": "林", "message": "我在东边的石阶。", "side": "left"},
    {"speaker": "许", "message": "我在灯下等你，雨停了再一块儿回去。", "side": "right"},
    {"speaker": "林", "message": "收到，我慢慢走过去。", "side": "left"}
  ]
}
```

```powershell
autobookforge convert lantern.txt --format epub --authored-chat chat.json --correct-level 0 --no-cover --font-embed none -o ./chat-output
```

- 章号从 0 开始；2–8 条对话。每条对应原稿相邻的两行，先是说话人，再是消息。行间可有空行。整个选段必须在清洗和纠错后的章节唯一、连续出现。
- 启用后整稿停止自动拼接短行、猜测场景标题，明确章节标记仍可用。原句不符或清单重复选段时，不替换已有 EPUB。
- 清单最大 16 KiB，说话人和消息分别不超过 48、640 字符。仅支持单独导出横排 EPUB，不与剧本选段、插图或其他结构选段、分段纹样组合。关闭样式仍先读说话人再读消息，没有依靠颜色或左右判断谁在说话。


## 与章首插图组合

可以在同一册里先呈现章节题名和插图，再读正文和气泡。图片可与对话位于同章，也可以布置在其他章；不需要给每章配图。

```powershell
autobookforge convert lantern.txt --format epub --authored-chat chat.json --inline-figure openers.json --correct-level 0 --no-cover --font-embed none -o ./illustrated-chat
```

按[章首插图清单](CHAPTER-OPENER-FIGURE.md)填写单张或多章选图，图集里的每个记录必须是 `chapter_opener`，不能混入段后插图。组合只支持离线横排 EPUB；即使图片和气泡处于同章，两者也独立验证。任一选段或选图失效都会停止导出，不静默退回单一版式。图片替代文字、图注与对话均保留在 EPUB 的原生正文结构内；这不是实机阅读器或印刷验证。
