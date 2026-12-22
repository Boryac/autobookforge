# 离线核对 EPUB 插图交付件

适用情形：你已导出 EPUB，想在交给编辑或排版同事前确认，书里使用的是指定的插图文件，并且图注、替代文本和插入位置没有写错。

## 准备三份文件

1. **已导出的 EPUB**，例如 `delivery/sample.epub`。
2. **核对清单**，例如 `delivery/plate.json`。它记录应当出现的文件、文字和位置，最好从交付清单填写，不要从待检查的 EPUB 反抄。
3. **独立的本地证据文件**，例如 `delivery/evidence.txt`。它可以是随交付保存的一份素材来源或许可记录。工具只比较文件字节的摘要，不判断记录是否真实、有效或适用于本次发行。

下面是合成示例。两个摘要值都要替换为预期文件的真实、小写 64 位 SHA-256：

```json
{
  "chapter": "EPUB/chap_0000.xhtml",
  "asset": "EPUB/images/figure-001.png",
  "derivative_sha256": "<已选定的交付用插图文件 SHA-256>",
  "evidence_sha256": "<独立保留的证据文件 SHA-256>",
  "alt": "潮尺与石阶",
  "credit": "图一：潮尺与石阶（示例署名）",
  "after_paragraph": "交接完成。"
}
```

`chapter` 和 `asset` 是压缩包内的路径，以 `/` 分隔，不是电脑上的文件路径。`credit` 填 EPUB 图注的完整文本；如果图注同时写了标题和署名，两者都要填。`after_paragraph` 填图前紧邻的一段纯文本，该段在指定章节内必须唯一。工具只支持此处的简单图文结构，不检查跨段、复杂标记或外链插图。

### 核对章节开场图

如果核对的是[章题后的开场图](CHAPTER-OPENER-FIGURE.md)，把核对声明中的 `after_paragraph` 去掉，换成 `"placement": "chapter_opener"` 和 `"chapter_title": "第一章 潮线"`。其余字段不变；这份声明不是生成 EPUB 时使用的插图清单。

核对程序要求指定章节内只有一个同名章题，结构依次为「章题 → 插图 → 章正文」，并核对包内 PNG 摘要、替代文本、图注和独立证据摘要。如果插图移入正文，即使图片字节没变也不通过。通过不等于来源真实、获得出版许可或所有阅读器都兼容。

在 PowerShell 中可从预先选定的文件计算摘要：

```powershell
(Get-FileHash -Algorithm SHA256 .\delivery\selected-plate.png).Hash.ToLowerInvariant()
(Get-FileHash -Algorithm SHA256 .\delivery\evidence.txt).Hash.ToLowerInvariant()
```

## 在仓库根目录运行

```text
python -B tools/check_publisher_asset.py delivery/sample.epub delivery/plate.json delivery/evidence.txt
```

通过时退出码为 `0`，结果为：

```json
{"ok": true, "findings": [], "scope": "bytes-and-authored-markup", "publication_approved": false}
```

退出码为 `1` 时先看 `findings`。例如，`derivative-mismatch` 表示包内素材字节与清单不同；`evidence-mismatch` 表示证据文件与清单不同；`figure-placement-mismatch` 表示找不到唯一的指定段落，或段落后没有紧邻的插图。不要只改清单让检查通过：先回到选定的素材、证据或排版稿核对。

命令仅访问显式传入的本地文件，不会访问网络或改写产物。输入上限：EPUB 128 MiB、章 XHTML 4 MiB、插图 8 MiB、证据 1 MiB、JSON 清单 16 KiB。重复 JSON 字段不接受。

## 可选：为交付留一份核对回执

如果交付后还要确认同事拿到的是同一份 EPUB、清单和证据，可在仓库根目录运行：

```text
python -B tools/publisher_asset_receipt.py delivery/sample.epub delivery/plate.json delivery/evidence.txt
```

预检通过才会把含三个 SHA-256 的 JSON 回执输出到终端。可自行保存这段 JSON，和交付文件一起保留；工具不会写入原文件。不通过时只返回问题，不生成回执。回执命令的 EPUB 上限是 **32 MiB**；只做预检时仍可使用上面的 **128 MiB** 检查命令。

三个摘要对应文件的精确字节。即使阅读内容不变，只改了 ZIP 注释或清单的空白，相应摘要也会变。回执没有签名，不能证明是谁生成的、何时生成，也不是版权确认、语义一致性判断、阅读器验收或出版批准。

还想知道书里插图实际有多少像素？可另跑[插图文件检查](EPUB-RASTER-AUDIT.md)，核对包内声明与解码尺寸。

## 一条命令核对同一份交付 EPUB

如果交付人还要确认图片能解码、正文中的本地样式表链接有效，可用这条综合命令。它在同一份 EPUB 字节快照上运行素材预检、选定插图的像素检查及正文样式表链接检查：

```text
python -B tools/check_epub_delivery.py delivery/sample.epub delivery/plate.json delivery/evidence.txt
```

命令接受最多 32 MiB 的 EPUB。只有三项检查均通过，且没有跳过的样式表检查项，才输出综合回执。结果中的 `stylesheets.checked` 和 `stylesheets.skipped` 分别列出已检查和跳过的数量；外链不会被访问。如果有跳过项，先由编辑核对范围，不要把它写成通过。

实测合成样书的结果是：2 条本地样式表链接通过、0 项跳过，插图为 PNG（1024 × 512 像素）；原测试证据生成回执，修改证据后退出码为 `1`、不生成回执。样书的证据是合成测试记录，不提供发行权利。这个无签名回执不是 EPUBCheck、读器验收、印样或出版批准。

## 哪些工作仍要另做

- **权利和批准**：摘要只说明字节一致。发行权限、署名口径、地区与版本限制，以及最终是否同意发布，仍由有权限的人判断。
- **电子阅读**：预检只核对包内文件与静态 XHTML，不检查图注是否真的显示、阅读器朗读、插图缩放或完整 EPUB 合规。另对同一产物运行 EPUBCheck、在目标阅读器中实测。
- **印刷**：纸张、颜色、出血和装订后的效果要看实际输出与印样，不从 EPUB 预检结果推断。
