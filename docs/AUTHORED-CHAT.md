# 把原稿里的对话排成 EPUB 气泡

每轮由两行原文组成：先写说话者，再写消息。可用空行隔开，但所选的 2–8 轮在原文非空行中须连续且只出现一次。气泡左右由作者选择，不改变说话顺序；不会拆解「姓名：消息」一行或猜测说话者。

以下为单章 UTF-8 `chat.txt` 示例：

```text
小林
桥边的灯又亮了。

小雨
我来接你。
```

对应的 `chat.json`：

```json
{
  "chapter_index": 0,
  "turns": [
    { "speaker": "小林", "message": "桥边的灯又亮了。", "side": "left" },
    { "speaker": "小雨", "message": "我来接你。", "side": "right" }
  ]
}
```

```powershell
autobookforge convert chat.txt --format epub --authored-chat chat.json --correct-level 0 --no-cover --font-embed none -o ./out
```

也可在 Studio 从桌面导入一份未修改的单章纯段落 TXT，打开「制作作者旁注清单」并选择「对话气泡」。重新选中原始 UTF-8 TXT（最大 256 KiB）进行所有非空原文行的精确核对。指定起始行、轮数和每轮位置，查看原文后下载 `chat.json`。左右气泡和输出版式只在 Python CLI 生效，不在 Studio 原生预览或导出中生效。

说话者最多 48 个字符，消息最多 640 个字符，清单最大 16 KiB。CLI 会对清洗和分章后的文本重新核对；由其他分章规则或校对修改造成的不匹配不能用此清单导出。这里示范单独导出横排 EPUB。CLI 另支持离线章首插图组合，不支持段后插图或分段纹样；Studio 清单不添加插图。JSON 包含原稿文字，请按原稿的私密级别处理。
