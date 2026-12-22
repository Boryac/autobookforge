# 在 Web Reader 发布一段作者译文

本功能只发布作者明确提供的译文，不发起翻译，也不判断译文的准确性。准备原稿 JSON，用 `(Get-FileHash -Algorithm SHA256 .\book.json).Hash.ToLowerInvariant()` 取原始文件摘要，再写下面的清单：

```json
{
  "schema_version": 1,
  "source_sha256": "<原稿文件摘要>",
  "chapter": 1,
  "paragraph": 2,
  "anchor": "整段原文",
  "language": "ar",
  "direction": "rtl",
  "translation": "النص العربي"
}
```

章、段按 Reader 导入后的次序从 1 开始，不计分隔块。锚点必须与导入后去掉首尾空白的整段完全相同。译文语种和 ltr／rtl 方向均须明确填写，不猜测。清单上限 128 KiB，译文不超过 4,000 个 UTF-16 单元。

```powershell
node tools/web-reader/package.mjs --input book.json --out reader-full --full --public-translation translation.json
node tools/web-reader/package.mjs --input book.json --out reader-trial --trial-chapters 1 --last-chapter-paragraphs 1 --public-translation translation.json
```

使用单段清单时只发布一段公开译文。译文跟在目标原文之后，原文跨页时跟在最后一片之后。打印 HTML 也沿用相同顺序和语种／方向标记。试读范围外的译文及其元数据不会进入试读包。不会覆盖旧目录或上传；带公开译文的版本暂不参与 v1 修订增量或段落问题卡。

## 同一书稿发布多段译文

原有单段清单不需要改。要发布 2–8 对译文，使用顶层 `schema_version`、`source_sha256` 和 `pairs` 数组。把单段清单其余六个字段放到每条记录，章段坐标不可重复；清单上限 512 KiB。各段可声明不同语种和方向，实际显示顺序按原稿，而不是按清单排列。试读只保留公开范围内的译文；它不会提供整份译文清单或翻译记忆导出。

对于跨页的原文段落，每个前续页都可点击 **阅读本段译文**，直接打开作者提供的整段译文。
点击 **返回对应原文** 会回到包含原先阅读位置的现有分页，即使阅读设置已经调整。
该位置只保留到当前译文往返结束、主动翻页、隐藏译文或切换章节，不推断句子级的对应。
