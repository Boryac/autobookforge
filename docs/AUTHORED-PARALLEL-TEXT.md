# EPUB 双语对照：已有原文与译文

用 `--parallel-text` 把一章中已有的一对相邻段落排成双语对照。该选项不翻译文本，也不自动匹配段落。只指定你已经核对的原文和译文。

## 试排一对段落

把这段虚构样稿保存为 UTF-8 文件 `letter.txt`：

```text
一封旧信

第一章 来信

旧信没有署名。

لم تحمل الرسالة توقيعًا.

卷后说明。
```

把这份 UTF-8 清单保存为 `parallel.json`：

```json
{
  "chapter_index": 0,
  "source": "旧信没有署名。",
  "translation": "لم تحمل الرسالة توقيعًا.",
  "source_lang": "zh-Hans",
  "translation_lang": "ar",
  "source_dir": "ltr",
  "translation_dir": "rtl"
}
```

```powershell
autobookforge convert letter.txt --format epub --parallel-text parallel.json --correct-level 0 --no-cover --font-embed none -o ./parallel-output
```

`chapter_index` 从 0 开始，指最终生成的章节索引。清单的另外六项分别是两段文字、各自的语言标签，以及各自的阅读方向（`ltr` 从左到右，`rtl` 从右到左）。清单上限 16 KiB，不接受重复或额外的字段。

## 排查与验证

- 原文和译文必须在清洗、纠错后的选定章内唯一地连续出现，且原文在前。两段之间可有空行。定位失败时，检查章号、字词和标点，不要用模糊匹配代替。
- 单对可以使用上面的原样清单。要排多对，请将每一对的七字段对象放入顶层 `pairs` 数组（例如 `{"pairs": [第一对的对象, 第二对的对象]}`，其中中文占位语需替换为实际 JSON 对象）。每次最多 16 对，仍受 16 KiB 限制。可跨章；同一正文段不可重复选用，最终顺序按原稿而非数组排列。只支持单独输出 EPUB。不可同时使用 `--annal-record`、`--inline-figure` 或 `--ornament segment`。
- EPUB 内保留原文在前、译文在后的阅读顺序及各段语言和方向。Windows Chrome 对合成样稿包内 XHTML 的检查显示：778 像素横排为双栏，320 像素为单列；关闭样式后也按原文、译文顺序单列呈现。在上述宽度及 200% 文字测试中未发现横向溢出。
- 这些结果不是实际 EPUB 阅读器、竖排双语或印刷兼容性认证。交付前，请在目标阅读器上检查两种语言的字体与段落方向。
