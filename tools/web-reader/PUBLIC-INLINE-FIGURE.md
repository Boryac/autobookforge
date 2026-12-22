# 在 Web Reader 中打包一张公开章内插图

插图显示在作者指定段落之后。长段跨页时，读者读完该段才看到插图；打印页采用同一张图片和图注。请只选择您有权随该版本分发的图片，填写真实来源，打包器不判断授权。

1. 准备 Studio BookAst 或 Rust Book IR JSON，以及一张静态 PNG。
2. 把 PNG 与插图清单放在同一目录。文件名仅可使用英文字母、数字、下划线和短横线，后缀为 `.png`。
3. 记录书稿 JSON 和 PNG 原文件的 SHA-256；在 PowerShell 运行：

```powershell
(Get-FileHash -Algorithm SHA256 .\book.json).Hash.ToLowerInvariant()
(Get-FileHash -Algorithm SHA256 .\chapter.png).Hash.ToLowerInvariant()
```

示例中两个摘要和锚点都是占位内容，须替换：

```json
{
  "schema_version": 1,
  "source_sha256": "<原稿 JSON 的 SHA-256>",
  "chapter": 1,
  "paragraph": 2,
  "anchor": "这是目标段落的完整原文。",
  "file": "chapter.png",
  "sha256": "<原始 PNG 的 SHA-256>",
  "alt": "浅砂色地面上交错的潮汐曲线。",
  "caption": "图一：潮线纹样",
  "credit": "作者原创"
}
```

章、段从 1 开始，按 Reader 导入后的顺序，不计分隔块；标题等可见块也占一个位置。锚点要匹配导入后去掉首尾空白的整段。单图格式中的 PNG 不超过 1 MiB，任一边不超过 4096 像素，总像素不超过 4,194,304；不接受动画或 PNG 文本元数据。单图清单不超过 96 KiB。

```powershell
node tools/web-reader/package.mjs --input book.json --out reader-full --full --public-inline-figure chapter-figure.json
node tools/web-reader/package.mjs --input book.json --out reader-trial --trial-chapters 1 --last-chapter-paragraphs 1 --public-inline-figure chapter-figure.json
```

打包器不会覆盖旧目录，也不会上传。若试读不包含锚点，就不打开图片文件，也不发布图、图注、替代文字或来源。打包内的图以 PNG 原始字节的 Base64 形式嵌入，可离线阅读和打印，每张图使目录 JSON 最多增加约 1.34 MiB。带图版本暂不支持 v1 修订增量或段落问题卡；可用完整版本 JSON。浏览器印样不是实体印刷验收。

## 同时为多章配图

同一命令也接受 `figures` 清单。把 2–4 条插图记录放入该数组，原稿摘要只写在顶层；数组中的每条记录保留上一节除 `schema_version`、`source_sha256` 外的字段。每章只能选一张，每张 PNG 必须使用不同的文件名。书的章节和插图顺序始终以原稿为准，不由数组排序决定。

多章清单上限为 384 KiB。实际打包的 PNG 压缩文件合计不得超过 2 MiB，单张上限仍为 1 MiB。试读仍只打开入选段落的图片，也不会公开未入选图的名称、图注或其他信息；因此全书和试读可能分别通过不同的总容量检查。
