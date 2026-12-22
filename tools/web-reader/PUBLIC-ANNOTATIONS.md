# 给 Web Reader 添加公开作者注释

1. 用 Studio 导出书稿 JSON，或使用同一份 Rust Book IR JSON。
2. 单独写好要公开的注释清单。不要把读者的私人批注备份当作这份清单。
3. 打包后分别打开全书与试读，核对注释的位置和公开范围。

在 PowerShell 中，用下面的命令获得原稿原始文件的摘要：

```powershell
(Get-FileHash -Algorithm SHA256 .\book.json).Hash.ToLowerInvariant()
```

将摘要填入 `public-annotations.json`。下例的摘要和段落文字是占位内容，须替换：

```json
{
  "schema_version": 1,
  "source_sha256": "<替换为原稿文件的 SHA-256 小写值>",
  "notes": [
    {
      "chapter": 1,
      "paragraph": 1,
      "anchor": "这是要插入注释的整段原文。",
      "id": "author-note-1",
      "label": "作者注",
      "text": "这段注释会随作品公开。"
    }
  ]
}
```

`chapter`、`paragraph` 从 1 开始。段落按 Reader 导入后的顺序计数：不数分隔块，标题等可见正文块也占一个位置。粘贴目标段的完整文字，不含被导入器移除的首尾空白。改写、重排或重新保存原稿后，重新核对目标并更新摘要。清单须是普通 UTF-8 文件，不超过 256 KiB；最多 100 条注释，ID 不得重用。

```powershell
node tools/web-reader/package.mjs --input book.json --out reader-full --full --public-annotations public-annotations.json
node tools/web-reader/package.mjs --input book.json --out reader-trial --trial-chapters 1 --last-chapter-paragraphs 1 --public-annotations public-annotations.json
```

- 打包器不会覆盖旧输出目录，也不会上传。清单未经校验或与当前原稿不匹配时，不会创建新输出。
- 全书包和试读包只保留各自公开范围内的注释。试读范围外的注释、匹配用的原文锚点和原稿摘要不会随包保存。
- Reader 中可在目标段后展开注释；打印页也会显示公开注释。私人批注、授权和真人阅读器验收不在这一步处理。

在分页阅读中，如果从一个尚未读完的段落页打开作者注释，调整字号、行距或行宽后，
当前打开的注释仍会留在可见页。点击「返回对应原文」会定位到包含原来阅读位置的
重新分割页；页码可以变化。这个返回位置只属于当前打开的注释，切换章节或主动翻页后
不会跨页面保留。
