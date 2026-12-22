# EPUB 章末注释

用 `--scholarly-note` 给已有正文段落挂一条作者提供的章末注释。读者可以从正文注号跳到章末，点「返回正文」回到同一个注号。正文里原有的同形注号仍是普通文字，不会自动变成链接。工具不核实引文或来源。

## 试注一段虚构文字

将正文保存为 UTF-8 文件 `gate.txt`：

```text
东门札记

第一章 查验

旧簿载东门木尺一具。

字样〔一〕是原稿普通字符。
```

将清单保存为 UTF-8 文件 `note.json`：

```json
{
  "chapter_index": 0,
  "paragraph": "旧簿载东门木尺一具。",
  "label": "〔一〕",
  "note": "据虚构的交接簿，木尺记入清册但未校准。"
}
```

```powershell
autobookforge convert gate.txt --format epub --scholarly-note note.json --correct-level 0 --no-cover --font-embed none -o ./note-output
```

## 清单约束

- 清单为本地 UTF-8 JSON，最多 16 KiB，仅接受上述四个字段。章号从 0 开始，按最终生成的章节计算。
- 原段必须与清洗、纠错后选定章内的一处正文完全吻合，包括标点。注号和注释须为单行，分别最多 40 和 4096 个字符。
- 一次添加一条注释，仅支持导出 EPUB；可与诗行选段或章首插图组合，但不能与段后插图、其他结构版式或分段纹样同时使用。若段落已变更或重复出现，导出会拒绝，而不是猜位置或覆盖已有文件。
- 在 Windows Chrome 中用合成 EPUB 的包内 XHTML 验证过：320 和 778 像素下，无论开启还是关闭样式，正文到章末及返回正文的链接都有效。真实 EPUB 阅读器的弹出注释、印刷页脚和分页尚未验证。

[诗行与章末注释可以组合](AUTHORED-VERSE.md#同一本-epub-加章末注释)，但注释必须指向诗节之外的普通段落。

要为带章末注释的章节配一张开篇图，可同时传入 `--inline-figure chapter.json` 和 `--scholarly-note note.json`。插图清单须选择 [章首模式](CHAPTER-OPENER-FIGURE.md)，不能用 `after_paragraph`。两份清单可选同一章或不同章；同章时顺序为章题 → 图与图注 → 正文和注号 → 章末注释。章名、图文件摘要或原段不匹配时不替换已有 EPUB。此组合不能再叠加诗行选段。

也可搭配[多章插图清单](CHAPTER-FIGURE-COLLECTION.md)，前提是每一项都选章首插图。只要有一项定位在段落后，就不能搭配章末注释。
