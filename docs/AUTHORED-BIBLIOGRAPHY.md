# 原稿引文与参考文献

一份明确的本地声明把正文中已有的引用标记连到书末参考文献，并保留逐处返回正文的链接。不会猜测哪段该加引文，也不会查找 DOI、补作者或出版信息、执行 CSL 转换或联网。

声明为 UTF-8 JSON，最大 48 KiB。允许 1–12 条文献，每条 1–4 处已存在的引用，每个选中段落只选一个标记；段落和标记必须在选中范围分别唯一且逐字匹配。参考文献按声明顺序，文献本身使用作者原样提供的整行记录，而非软件补填的元数据。

```json
{
  "schema": "autobookforge.authored-bibliography.v1",
  "entries": [
    {
      "marker": "[材料甲]",
      "reference": "示例档案：河岸巡查簿，示例页三。",
      "citations": [
        {"chapter_index": 0, "paragraph": "巡查簿[材料甲]保留了当天的测量原数。"}
      ]
    }
  ]
}
```

`chapter_index` 从零开始，按最终拆章顺序填写；`paragraph` 是完整可见原稿段落，不包含章标题。标记所在段落只增加内部链接，不替换原字符。未选择的相同标记仍保留为正文。若原稿编辑后出现重复或失配，需重新人工明确选择。

导出横排 EPUB（不使用 LLM）：

```powershell
autobookforge convert manuscript.txt --format epub --correct-level 0 --authored-bibliography bibliography.json
```

入口不与其他章内结构声明或分段装饰混用，已明确声明的公开版本历史可保留，并位于参考文献之后。未授权或失配时拒绝输出。验证范围为本地解析、原稿精确选择和 EPUB 内部往返链接，不等同于学术引用正确性、文献版权或阅读器/印刷验收。
