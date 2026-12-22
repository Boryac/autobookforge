# 明示出版链接与纸书二维码

统一使用一本书作者明确提供的同一个声明；程序不生成跟踪链接、不访问站点，也不核实链接归属。示例地址仅用于本地测试。

```json
{"chapter_index": 0, "label": "书目与补充资料", "url": "https://example.org/books/sample"}
```

原稿指定章节必须已有两条相邻非空行，分别为准确的标签和网址。缺失或重复不允许猜测位置。只有短明文 HTTPS、普通 DNS 域名和简单路径；不支持认证信息、查询参数、片段、百分号编码和局域网常用域名。即便满足这些限制，也不能证明地址真实、公开或永久有效；作者负责核对并同意公开。

在已装有 OpenCV QR 编码器/解码器的 Python 环境运行（不增加基础依赖，不自动安装）：

```powershell
$env:PYTHONPATH = 'src'
python tools/prepare_print_link.py path/to/link.json --out print-link-proof --size-mm 45
```

同目录中的新文件夹包含：
- **print-link.svg**：黑白矢量方块，四模块留白；尺寸用毫米记录。缩放后须重新进行打样。
- **receipt.json**：原始声明、SVG 的 SHA-256，二维码尺寸和本地栅格解码确认。

二维码本地生成并解码核对，测试再将实际 SVG 中的矩形栅格化并核对目标地址。不替代实体印刷、扫码设备、纸面反差及站点安全验收。不能自动插入封面、导出 PDF 或发布。新目录若发生写盘故障可能保留不完整草稿，不能将缺失凭据视为已验收；不会覆盖旧文件。

## 在 EPUB 里保留同一个链接

例如将以下原文保存为 UTF-8 的 `book.txt`，另存本文开头的清单为 `link.json`：

```text
湾口材料手册

第一章 样稿说明

正文先说明资料来源，再列出作者明确提供的一条链接。读者可以决定是否打开；程序不会自动跳转。

书目与补充资料

https://example.org/books/sample

原稿后面继续说明如何整理引用与笔记。
```

```powershell
autobookforge convert book.txt --format epub --authored-external-link link.json --correct-level 0 --no-cover --font-embed none -o ./link-output
```

链接文字保留作者的描述，也显示完整原网址，不加脚本、自动跳转或追踪。只保护原稿中这两行不被去广告规则清除；其他链接仍按原有清洗流程处理。启用后整稿不自动合并短行、不猜测场景标题，位置按最终章节再校验。只支持离线单独导出横排 EPUB，不配合 LLM、其他结构选段、插图或分段纹样。声明不匹配或原稿有重复选段时，不覆盖已有文件。已验证包内原生链接及可见文本；未开启网址，未验收具体阅读器。

## 合并交付核对

完成 EPUB 和矢量二维码后，可核对同一份声明及确切的 EPUB 文件：

```powershell
$epub = 'path/to/link-output/book.epub'
$sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $epub).Hash.ToLowerInvariant()
$env:PYTHONPATH = 'src'
python tools/prepare_print_link.py path/to/link.json --out print-link-proof --verify-epub $epub --epub-sha256 $sha
```

复查会重新栅格化实际 SVG 的矩形，不相信旧回执中的解码字段；并检查每个有序正文 XHTML、确认唯一精确标签和网址出现在指定章中的无隐藏标记链接。若声明、SVG 摘要、书文件或实际二维图案不一致即失败。结果只表示本地静态交付一致性，不代表目的站点可达、样书纸面实测或正式出版审批。

## Web 工作台手动准备纸书二维码

展开「外链与纸书二维码」，选作者已确认的链接 JSON、和它对应的 EPUB。文件指纹在浏览器内计算，不上传文件也不打开目标。可粘贴上一环节核验过的 EPUB SHA-256，确认选择的是同一成品。

复制命令到项目目录的 PowerShell，按提示指定相同的本地文件。原生工具会在读取时核对两份文件的指纹，先生成一个新目录里的二维码候选，再检查实际 SVG 与 EPUB 的链接是否一致。若 EPUB 不一致，生成的二维码仍只能作为未通过核验的候选保留。没有访问目标，也不代表纸书印刷或出版批准。
