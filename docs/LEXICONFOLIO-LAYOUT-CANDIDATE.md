# 词目：正文查词与书后释义

适合有一组已核对术语的读本、科普笔记或试读教辅。正文保持短一些的阅读栏，只给作者明确选中的词做可见链接。书末原有术语表使用单独版心，宽屏上词头在索引列，释义和相应正文返回链接组成同一条目；窄屏、打印和旧式阅读器按词头、释义、返回列表依序堆叠。不会自动找出相似词、补写释义或重排原作者的词目顺序。

将样稿保存为 UTF-8 的 notes.txt：

```text
第一章 水面

她用潮线判断昨晚的积水范围。

这里再次提到潮线，但这段并不是作者选中的注释位置。

她后来在图纸上记下观察地点，没有根据旧照片推断水位。

第二章 木匣

纸桥模型收在桌下的木匣里。

翻阅档案后，她找到另一处已经标注的潮线。

纸盒上的旧号码与另一份记录一致，她把两份资料放到一起。
```

将已核对的选择存为 glossary.json：

```json
{
  "entries": [
    {
      "term": "潮线",
      "definition": "此处指水退后留下的可观察边界，不用来代替正式测量数据。",
      "references": [
        {"chapter_index": 0, "paragraph": "她用潮线判断昨晚的积水范围。"},
        {"chapter_index": 1, "paragraph": "翻阅档案后，她找到另一处已经标注的潮线。"}
      ]
    },
    {
      "term": "纸桥",
      "definition": "这里特指供观察的纸质桥形模型。",
      "references": [
        {"chapter_index": 1, "paragraph": "纸桥模型收在桌下的木匣里。"}
      ]
    }
  ]
}
```

```powershell
autobookforge convert notes.txt --format epub --style lexiconfolio --authored-glossary glossary.json --correct-level 0 --font-embed none --no-cover -o ./lexicon-output
```

可用中文别名 `词目`。具体定位沿用[作者术语表清单](AUTHORED-GLOSSARY.md)。已核对实际 EPUB 的正文、定义、目录、词头以及三处双向链接，未选中的同词段落不会新增链接。不支持把布局当成术语内容核实、实机或印刷认证；外栏和焦点提示的实际视觉效果仍待验收。
